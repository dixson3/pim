//! EDN store files and sidecar logs (ADR 0021, plan `edn-file-journal`,
//! task `format`): printing, reading, the command chain, torn tails and
//! every refused defect.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use pim_core::{
    ActorId, BaseState, Iota, Journal, MemoryJournal, Mutation, Namespace, NodeId, Op, Props,
    RefKind, ReplicaId, Result as CoreResult, Store, Transactional,
};
use pim_document::store_file::{
    Command, Defect, FileKind, Form, LogHeader, LogMode, STORE_FORMAT, Sidecar, Snapshot,
    StoreFile, StoreFileError, StoreHeader, Tail, check_store_name, genesis_head, lock_path,
    print_command, print_command_checked, print_log_header, print_log_header_checked, print_record,
    print_record_checked, print_sidecar, print_snapshot, print_store_file, print_store_header,
    print_store_header_checked, read_form, read_sidecar, read_store, read_store_file, scan_lines,
    sidecar_path,
};
use pim_document::{AppCatalog, Code};
use serde_json::json;

const STORE_ID: &str = "0b9a54f2-6d0c-4a8e-9d1e-2f6f3c1a7e55";

// ---------------------------------------------------------------- fixtures

/// A journal that keeps each committed command's events together.
#[derive(Clone, Default)]
struct Capture {
    inner: MemoryJournal,
    commands: Rc<RefCell<Vec<Vec<Iota>>>>,
}

impl Journal for Capture {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> CoreResult<()> {
        self.append_batch(&[(ns.clone(), iotas.to_vec())])
    }

    fn append_batch(&mut self, sections: &[(Namespace, Vec<Iota>)]) -> CoreResult<()> {
        self.inner.append_batch(sections)?;
        let events: Vec<Iota> = sections.iter().flat_map(|(_, v)| v.clone()).collect();
        if !events.is_empty() {
            self.commands.borrow_mut().push(events);
        }
        Ok(())
    }

    fn replay(&self, ns: &Namespace) -> CoreResult<Vec<Iota>> {
        self.inner.replay(ns)
    }

    fn namespaces(&self) -> CoreResult<Vec<Namespace>> {
        self.inner.namespaces()
    }
}

fn header() -> StoreHeader {
    StoreHeader {
        id: STORE_ID.into(),
        log: LogMode::Inline,
    }
}

/// Six commands' worth of events: every kind of op, two namespaces, one
/// command spanning both, and strings that need escaping.
fn history() -> Vec<Vec<Iota>> {
    let capture = Capture::default();
    let mut s = Store::new(capture.clone(), ReplicaId::new("r1"));
    let work = Namespace::new("work");
    let cfg = Namespace::new("_config");
    let created = s
        .apply(
            &work,
            vec![
                Mutation::create(
                    "issue",
                    Props::from([
                        (
                            "title".into(),
                            json!("line one\nline two \"quoted\" \\ é ✓"),
                        ),
                        ("rank".into(), json!(3)),
                        ("ratio".into(), json!(0.25)),
                        ("meta".into(), json!({"k": [1, null, true, "x"]})),
                    ]),
                )
                .by("alice"),
                Mutation::create("issue", Props::new()),
                Mutation::create("rule", Props::new()),
            ],
        )
        .unwrap()
        .created;
    let [a, b, c] = created[..] else {
        panic!("three creates")
    };
    s.apply(
        &work,
        vec![
            Mutation::on(a, Op::LabelAdd { label: "p1".into() }),
            Mutation::on(
                a,
                Op::LabelAdd {
                    label: "tmp".into(),
                },
            ),
            Mutation::on(
                a,
                Op::LabelRemove {
                    label: "tmp".into(),
                },
            ),
            Mutation::edge_add(a, b, "blocks", Props::new()),
            Mutation::edge_add(b, c, "related", Props::from([("w".into(), json!(1))])),
            Mutation::ref_add(
                a,
                RefKind::Url,
                "https://example.com",
                Some("source".into()),
            ),
        ],
    )
    .unwrap();
    s.apply(
        &work,
        vec![
            Mutation::on(
                b,
                Op::Comment {
                    body: "first\nsecond\ttabbed".into(),
                },
            )
            .by("bob"),
            Mutation::on(
                a,
                Op::Set {
                    field: "rank".into(),
                    value: json!(null),
                },
            ),
        ],
    )
    .unwrap();
    // One command across two namespaces.
    s.begin().unwrap();
    s.apply(&cfg, vec![Mutation::create("binding", Props::new())])
        .unwrap();
    s.apply(
        &work,
        vec![Mutation::on(
            b,
            Op::Close {
                reason: Some("done".into()),
            },
        )],
    )
    .unwrap();
    s.commit().unwrap();
    s.apply(
        &work,
        vec![
            Mutation::on(b, Op::Reopen),
            Mutation::on(
                c,
                Op::GateResolve {
                    by: ActorId::new("carol"),
                },
            ),
            Mutation::on(c, Op::Tombstone),
        ],
    )
    .unwrap();
    let eid = s.get(&a).unwrap().edges_out[0].id;
    let rid = s.get(&a).unwrap().refs[0].id;
    s.apply(
        &work,
        vec![
            Mutation::on(a, Op::EdgeRemove { id: eid }),
            Mutation::on(a, Op::RefRemove { id: rid }),
        ],
    )
    .unwrap();
    let mut commands = capture.commands.borrow().clone();
    assert_eq!(commands.len(), 6);
    // Fixed event times, so the fixture is the same on every call. Content
    // ids do not depend on `at`.
    for e in commands.iter_mut().flatten() {
        e.at = 1_700_000_000_000 + e.lamport as i64;
    }
    commands
}

/// Chain `batches` as commands after `(parent, seq)`.
fn chain(parent: &str, seq: u64, batches: &[Vec<Iota>]) -> Vec<Command> {
    let mut head = parent.to_string();
    let mut out = Vec::new();
    for (i, events) in batches.iter().enumerate() {
        let c = Command {
            seq: seq + 1 + i as u64,
            parent: head,
            events: events.clone(),
        };
        head = c.digest();
        out.push(c);
    }
    out
}

/// The reducer state after `batches`.
fn base_after(batches: &[Vec<Iota>]) -> BaseState {
    let mut journal = MemoryJournal::new();
    for events in batches {
        for e in events {
            journal.append(&e.ns, std::slice::from_ref(e)).unwrap();
        }
    }
    Store::open(journal, ReplicaId::new("r1"))
        .unwrap()
        .base_state()
}

/// An uncompressed store file: header and all six commands.
fn inline_store() -> (String, Vec<Command>) {
    let commands = chain(&genesis_head(STORE_ID), 0, &history());
    let text = print_store_file(&header(), None, &commands).unwrap();
    (text, commands)
}

/// A compressed store file: the first `folded` commands as records and a
/// snapshot, then the rest as commands.
fn compressed_store(folded: usize) -> (String, Snapshot, Vec<Command>) {
    let batches = history();
    let all = chain(&genesis_head(STORE_ID), 0, &batches);
    let snapshot = Snapshot {
        head: if folded == 0 {
            genesis_head(STORE_ID)
        } else {
            all[folded - 1].digest()
        },
        seq: folded as u64,
        base: base_after(&batches[..folded]),
    };
    let rest = all[folded..].to_vec();
    let text = print_store_file(&header(), Some(&snapshot), &rest).unwrap();
    (text, snapshot, rest)
}

/// Offset and text (without newline) of every line.
fn lines(text: &str) -> Vec<(usize, &str)> {
    scan_lines(text.as_bytes())
        .lines
        .into_iter()
        .map(|(o, b)| (o, std::str::from_utf8(b).unwrap()))
        .collect()
}

/// Replace line `i` (0-based) of `text` with `with` (no newline).
fn replace_line(text: &str, i: usize, with: &str) -> String {
    let mut out = String::new();
    for (k, (_, l)) in lines(text).into_iter().enumerate() {
        out.push_str(if k == i { with } else { l });
        out.push('\n');
    }
    out
}

/// Insert `line` (no newline) before line `i`.
fn insert_line(text: &str, i: usize, line: &str) -> String {
    let at = lines(text).get(i).map_or(text.len(), |(o, _)| *o);
    format!("{}{line}\n{}", &text[..at], &text[at..])
}

fn refused(r: Result<StoreFile, StoreFileError>, defect: Defect) -> StoreFileError {
    let e = r.expect_err("the file must be refused");
    assert_eq!(e.defect, defect, "{e}");
    // The diagnostic names the file and the byte offset.
    let shown = e.to_string();
    assert!(shown.contains(&format!("byte {}", e.offset)), "{shown}");
    assert!(shown.contains(e.defect.as_str()), "{shown}");
    e
}

/// `e` points into line `i` of `text`.
fn in_line(e: &StoreFileError, text: &str, i: usize) {
    let (start, l) = lines(text)[i];
    assert!(
        (start..=start + l.len()).contains(&e.offset),
        "offset {} is not in line {i} ({start}..{})",
        e.offset,
        start + l.len()
    );
}

// ------------------------------------------------------------ round trips

#[test]
fn store_with_records_snapshot_and_commands_round_trips() {
    let (text, snapshot, rest) = compressed_store(4);
    assert!(snapshot.base.records.len() >= 4);
    assert_eq!(rest.len(), 2);

    let read = read_store_file(text.as_bytes()).unwrap();
    assert_eq!(
        read,
        StoreFile {
            header: header(),
            snapshot: Some(snapshot.clone()),
            commands: rest.clone(),
            tail: Tail::Clean,
        }
    );
    // Print then read is identical, and so is read then print.
    assert_eq!(read.print().unwrap(), text);
    // Sequence numbers and the chain continue from the snapshot.
    assert_eq!(rest[0].seq, snapshot.seq + 1);
    assert_eq!(rest[0].parent, snapshot.head);
    assert_eq!(read.seq(), 6);
    assert_eq!(read.head(), rest[1].digest());

    // One form per line: header, records, snapshot, commands.
    let ls = lines(&text);
    assert_eq!(ls.len(), 1 + snapshot.base.records.len() + 1 + rest.len());
    assert!(text.ends_with('\n'));
    assert!(
        ls[0]
            .1
            .starts_with("(pim {:format :pim/store :version 1 :id ")
    );
    assert!(ls[1].1.starts_with("(record {"));
    assert!(ls[ls.len() - 3].1.starts_with("(snapshot {:head "));
    assert!(ls[ls.len() - 1].1.starts_with("(command {:seq 6 :parent "));
    // Every line is one form the line reader accepts on its own.
    for (_, l) in &ls {
        read_form(l.as_bytes()).unwrap();
    }

    // A store compressed before any command, and one with no commands left.
    for folded in [0, 6] {
        let (text, snapshot, rest) = compressed_store(folded);
        let read = read_store_file(text.as_bytes()).unwrap();
        assert_eq!(read.snapshot.as_ref(), Some(&snapshot));
        assert_eq!(read.commands, rest);
        assert_eq!(read.seq(), 6);
        assert_eq!(read.print().unwrap(), text);
        // Tombstoned nodes are records like any other.
        assert_eq!(
            snapshot.base.records.iter().any(|r| r.node.tombstoned),
            folded == 6
        );
    }
}

#[test]
fn uncompressed_store_and_sidecar_round_trip() {
    let (text, commands) = inline_store();
    let read = read_store_file(text.as_bytes()).unwrap();
    assert_eq!(read.header, header());
    assert_eq!(read.snapshot, None);
    assert_eq!(read.commands, commands);
    assert_eq!(read.tail, Tail::Clean);
    assert_eq!(read.print().unwrap(), text);
    assert_eq!(commands[0].seq, 1);
    assert_eq!(commands[0].parent, genesis_head(STORE_ID));
    // Newlines inside strings are escaped: the comment with a newline is
    // on one line.
    assert_eq!(lines(&text).len(), 1 + commands.len());
    assert!(text.contains(r#""first\nsecond\ttabbed""#));

    // A header-only store.
    let empty = print_store_header(&header());
    let read = read_store_file(empty.as_bytes()).unwrap();
    assert_eq!((read.seq(), read.head()), (0, genesis_head(STORE_ID)));
    assert!(read.commands.is_empty());

    // A sidecar that continues after command 2.
    let log_header = LogHeader {
        store: STORE_ID.into(),
        base: commands[1].digest(),
        seq: 2,
    };
    let log = print_sidecar(&log_header, &commands[2..]).unwrap();
    let read = read_sidecar(log.as_bytes()).unwrap();
    assert_eq!(read.header, log_header);
    assert_eq!(read.commands, commands[2..]);
    assert_eq!(read.tail, Tail::Clean);
    assert_eq!(read.print().unwrap(), log);
    assert_eq!(read.seq(), 6);
    assert_eq!(read.head(), commands[5].digest());
    assert!(log.starts_with("(pim {:format :pim/store-log :version 1 :store "));

    // The two together.
    let store = print_store_file(&header(), None, &commands[..2]).unwrap();
    let content = read_store(store.as_bytes(), Some(log.as_bytes())).unwrap();
    assert!(matches!(content.sidecar, Sidecar::Live(_)));
    assert_eq!(content.commands().cloned().collect::<Vec<_>>(), commands);
    assert_eq!(content.seq(), 6);
    assert_eq!(content.head(), commands[5].digest());
    assert_eq!(content.base(), BaseState::default());
    // Without the sidecar the store is two commands long.
    let alone = read_store(store.as_bytes(), None).unwrap();
    assert_eq!(alone.sidecar, Sidecar::Absent);
    assert_eq!(alone.seq(), 2);

    // A sidecar after a snapshot.
    let (store, snapshot, rest) = compressed_store(3);
    let store_only = print_store_file(&header(), Some(&snapshot), &[]).unwrap();
    let log = print_sidecar(
        &LogHeader {
            store: STORE_ID.into(),
            base: snapshot.head.clone(),
            seq: 3,
        },
        &rest,
    )
    .unwrap();
    let content = read_store(store_only.as_bytes(), Some(log.as_bytes())).unwrap();
    assert_eq!(content.base(), snapshot.base);
    assert_eq!(content.commands().cloned().collect::<Vec<_>>(), rest);
    let inline = read_store(store.as_bytes(), None).unwrap();
    assert_eq!(
        (content.head(), content.seq()),
        (inline.head(), inline.seq())
    );
}

#[test]
fn printing_is_deterministic() {
    let (a, ..) = compressed_store(4);
    let (b, ..) = compressed_store(4);
    assert_eq!(a, b);
    let (a, commands) = inline_store();
    let (b, _) = inline_store();
    assert_eq!(a, b);
    for c in &commands {
        assert_eq!(print_command(c).unwrap(), print_command(c).unwrap());
        assert_eq!(print_command_checked(c).unwrap(), print_command(c).unwrap());
    }
    let (_, snapshot, _) = compressed_store(4);
    assert_eq!(
        print_snapshot(&snapshot).unwrap(),
        print_snapshot(&snapshot).unwrap()
    );
    for r in &snapshot.base.records {
        assert_eq!(print_record_checked(r).unwrap(), print_record(r).unwrap());
    }
    assert_eq!(
        print_store_header_checked(&header()).unwrap(),
        print_store_header(&header())
    );
    let log = LogHeader {
        store: STORE_ID.into(),
        base: genesis_head(STORE_ID),
        seq: 0,
    };
    assert_eq!(
        print_log_header_checked(&log).unwrap(),
        print_log_header(&log)
    );
}

#[test]
fn log_setting_does_not_change_the_genesis_head() {
    let commands = chain(&genesis_head(STORE_ID), 0, &history());
    let sidecar_header = StoreHeader {
        id: STORE_ID.into(),
        log: LogMode::Sidecar,
    };
    let inline = print_store_file(&header(), None, &commands).unwrap();
    let sidecar = print_store_file(&sidecar_header, None, &commands).unwrap();
    assert_ne!(inline, sidecar);
    assert!(sidecar.starts_with(&format!(
        "(pim {{:format :pim/store :version 1 :id \"{STORE_ID}\" :log :sidecar}})\n"
    )));
    let a = read_store_file(inline.as_bytes()).unwrap();
    let b = read_store_file(sidecar.as_bytes()).unwrap();
    assert_eq!(a.genesis(), b.genesis());
    assert_eq!(a.genesis(), genesis_head(STORE_ID));
    // The same commands chain under either setting.
    assert_eq!(a.commands, b.commands);
    assert_eq!(a.head(), b.head());
    assert_eq!(b.header.log, LogMode::Sidecar);
    // The identity is the format, the version and the id.
    assert_ne!(genesis_head(STORE_ID), genesis_head("another-store"));
}

// --------------------------------------------------------------- torn tail

/// Truncate `text` at every byte offset inside its final line and check
/// the reader returns the state before that line with a torn tail there.
fn check_truncations<T: PartialEq + std::fmt::Debug>(
    text: &str,
    read: impl Fn(&[u8]) -> (Vec<Command>, Tail, T),
) {
    let (full, tail, _) = read(text.as_bytes());
    assert_eq!(tail, Tail::Clean);
    let (start, last) = *lines(text).last().unwrap();
    assert!(last.starts_with("(command "));
    let (before, tail, state) = read(&text.as_bytes()[..start]);
    assert_eq!(tail, Tail::Clean);
    assert_eq!(before, full[..full.len() - 1]);

    // Every proper prefix of the line: torn, and the state is the state
    // before the command.
    for cut in start + 1..start + last.len() {
        let (commands, tail, got) = read(&text.as_bytes()[..cut]);
        assert_eq!(tail, Tail::Torn { offset: start }, "cut {cut}");
        assert_eq!(commands, before, "cut {cut}");
        assert_eq!(got, state, "cut {cut}");
    }
    // The whole line without its newline: committed.
    let (commands, tail, _) = read(&text.as_bytes()[..start + last.len()]);
    assert_eq!(tail, Tail::Unterminated { offset: start });
    assert_eq!(commands, full);
}

#[test]
fn truncation_inside_the_final_command_is_a_torn_tail() {
    let store = |bytes: &[u8]| {
        let f = read_store_file(bytes).unwrap();
        let state = (f.head(), f.seq(), f.snapshot.clone());
        (f.commands, f.tail, state)
    };
    let (text, _) = inline_store();
    check_truncations(&text, store);
    // A store whose only command follows the header.
    let commands = chain(&genesis_head(STORE_ID), 0, &history()[..1]);
    let text = print_store_file(&header(), None, &commands).unwrap();
    check_truncations(&text, store);
    // After a snapshot.
    let (text, ..) = compressed_store(5);
    check_truncations(&text, store);

    // A sidecar.
    let (_, commands) = inline_store();
    let log = print_sidecar(
        &LogHeader {
            store: STORE_ID.into(),
            base: commands[2].digest(),
            seq: 3,
        },
        &commands[3..],
    )
    .unwrap();
    check_truncations(&log, |bytes: &[u8]| {
        let f = read_sidecar(bytes).unwrap();
        let state = (f.head(), f.seq());
        (f.commands, f.tail, state)
    });
}

#[test]
fn final_command_without_its_newline_is_committed() {
    let (text, commands) = inline_store();
    let cut = text.strip_suffix('\n').unwrap();
    let start = lines(&text).last().unwrap().0;
    let read = read_store_file(cut.as_bytes()).unwrap();
    assert_eq!(read.tail, Tail::Unterminated { offset: start });
    assert_eq!(read.commands, commands);
    assert_eq!(read.head(), commands[5].digest());

    // A complete command that does not chain was never acknowledged.
    let stray = Command {
        seq: 7,
        parent: genesis_head("another-store"),
        events: commands[0].events.clone(),
    };
    let line = print_command(&stray).unwrap();
    let with_stray = format!("{text}{}", line.strip_suffix('\n').unwrap());
    let read = read_store_file(with_stray.as_bytes()).unwrap();
    assert_eq!(read.tail, Tail::Torn { offset: text.len() });
    assert_eq!(read.commands, commands);
    // Terminated, the same line is a defect, not a torn tail.
    let e = refused(
        read_store_file(format!("{text}{line}").as_bytes()),
        Defect::BrokenChain,
    );
    assert_eq!(e.offset, text.len());

    // Any other unterminated final line is torn too.
    for junk in ["(", "(command", "garbage", "(frob 1)", " "] {
        let read = read_store_file(format!("{text}{junk}").as_bytes()).unwrap();
        assert_eq!(read.tail, Tail::Torn { offset: text.len() }, "{junk:?}");
        assert_eq!(read.commands, commands);
    }
}

#[test]
fn damage_in_an_earlier_line_is_refused_never_a_torn_tail() {
    let (inline, _) = inline_store();
    let (compressed, ..) = compressed_store(4);

    for text in [&inline, &compressed] {
        let ls = lines(text);
        // A deleted closing delimiter in any line but the last.
        for (start, l) in &ls[..ls.len() - 1] {
            let close = start + l.len() - 1;
            assert_eq!(text.as_bytes()[close], b')');
            let damaged = format!("{}{}", &text[..close], &text[close + 1..]);
            let e = read_store_file(damaged.as_bytes()).expect_err("deleted delimiter");
            assert!(e.offset >= *start && e.offset <= close, "{e}");
        }
        // A removed newline joining two lines.
        for (start, _) in &ls[1..] {
            let nl = start - 1;
            assert_eq!(text.as_bytes()[nl], b'\n');
            let damaged = format!("{}{}", &text[..nl], &text[nl + 1..]);
            let e = read_store_file(damaged.as_bytes()).expect_err("joined lines");
            assert!(e.offset < *start, "{e}");
        }
    }

    // A flipped byte anywhere in the uncompressed file, final line
    // included: every byte is covered by the header identity, a digest or
    // the printed form. The one exception is the file's last byte, the
    // newline that ends the final line (checked below).
    let bytes = inline.as_bytes();
    for i in 0..bytes.len() - 1 {
        for mask in [0x01u8, 0x20] {
            let mut damaged = bytes.to_vec();
            damaged[i] ^= mask;
            assert!(
                read_store_file(&damaged).is_err(),
                "byte {i} ^ {mask:#x} was accepted"
            );
        }
    }
    // In a compressed file the header's id is not covered by the snapshot
    // (the chain no longer starts at genesis); every later byte is.
    let bytes = compressed.as_bytes();
    let first = lines(&compressed)[1].0;
    for i in first..bytes.len() - 1 {
        let mut damaged = bytes.to_vec();
        damaged[i] ^= 0x01;
        assert!(read_store_file(&damaged).is_err(), "byte {i} was accepted");
    }

    // Damage to the final newline itself leaves a final line with no
    // newline that is not a valid command. That is the torn-tail rule: the
    // only line it can ever leave out is the last one.
    let (start, _) = *lines(&inline).last().unwrap();
    let mut damaged = inline.clone().into_bytes();
    *damaged.last_mut().unwrap() ^= 0x01;
    let read = read_store_file(&damaged).unwrap();
    assert_eq!(read.tail, Tail::Torn { offset: start });
    assert_eq!(read.commands.len(), 5);
}

// ---------------------------------------------------------------- refusals

#[test]
fn a_file_without_a_complete_header_is_refused() {
    let (text, _) = inline_store();
    let header_len = lines(&text)[0].1.len();
    for cut in 0..=header_len {
        let e = refused(
            read_store_file(&text.as_bytes()[..cut]),
            Defect::MissingHeader,
        );
        assert_eq!(e.offset, 0, "cut {cut}");
        assert_eq!(e.file, FileKind::Store);
    }
    // With its newline the header alone is a valid store.
    read_store_file(&text.as_bytes()[..header_len + 1]).unwrap();
    // The same for a sidecar.
    let log = print_log_header(&LogHeader {
        store: STORE_ID.into(),
        base: genesis_head(STORE_ID),
        seq: 0,
    });
    for cut in 0..log.len() - 1 {
        let e = read_sidecar(&log.as_bytes()[..cut]).unwrap_err();
        assert_eq!((e.defect, e.offset), (Defect::MissingHeader, 0));
        assert_eq!(e.file, FileKind::Sidecar);
    }
    // A file that starts with something else.
    let e = refused(
        read_store_file(lines(&text)[1].1.as_bytes()),
        Defect::MissingHeader,
    );
    assert_eq!(e.offset, 0);
    refused(
        read_store_file(format!("{}\n", lines(&text)[1].1).as_bytes()),
        Defect::MissingHeader,
    );
    // Each file refuses the other's header.
    refused(read_store_file(log.as_bytes()), Defect::UnknownFormat);
    assert_eq!(
        read_sidecar(text.as_bytes()).unwrap_err().defect,
        Defect::UnknownFormat
    );
    // An unknown format or version in the header.
    let other = text.replacen(":pim/store ", ":pim/document ", 1);
    refused(read_store_file(other.as_bytes()), Defect::UnknownFormat);
    let other = text.replacen(":version 1 ", ":version 2 ", 1);
    refused(
        read_store_file(other.as_bytes()),
        Defect::UnsupportedVersion,
    );
}

#[test]
fn a_command_with_a_wrong_digest_parent_or_sequence_is_refused() {
    let (text, commands) = inline_store();
    let ls = lines(&text);

    // Wrong digest: the recorded digest is not the command's.
    let line = ls[3].1.replacen(&commands[2].digest(), &"0".repeat(64), 1);
    assert_ne!(line, ls[3].1);
    let damaged = replace_line(&text, 3, &line);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::BadDigest);
    in_line(&e, &text, 3);
    // Wrong event digest.
    let digest = pim_document::instance::event_digest(&commands[2].events[0]);
    let line = ls[3].1.replacen(&digest, &"0".repeat(64), 1);
    let damaged = replace_line(&text, 3, &line);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::BadDigest);
    in_line(&e, &text, 3);
    // A changed event time: the event digest excludes `at`, the command
    // digest does not.
    let at = commands[2].events[0].at;
    let line = ls[3]
        .1
        .replacen(&format!("\"at\" {at}"), &format!("\"at\" {}", at + 1), 1);
    assert_ne!(line, ls[3].1);
    let damaged = replace_line(&text, 3, &line);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::BadDigest);
    in_line(&e, &text, 3);

    // Wrong parent, with a digest that is right for what the line says.
    let forged = Command {
        parent: commands[0].digest(),
        ..commands[2].clone()
    };
    let line = print_command(&forged).unwrap();
    let damaged = replace_line(&text, 3, line.trim_end());
    let e = refused(read_store_file(damaged.as_bytes()), Defect::BrokenChain);
    assert_eq!(e.offset, ls[3].0);

    // A sequence gap, again self-consistent.
    let forged = Command {
        seq: 4,
        ..commands[2].clone()
    };
    let line = print_command(&forged).unwrap();
    let damaged = replace_line(&text, 3, line.trim_end());
    let e = refused(read_store_file(damaged.as_bytes()), Defect::SequenceGap);
    assert_eq!(e.offset, ls[3].0);
    // A dropped command line is a gap at the next one.
    let dropped = format!("{}{}", &text[..ls[3].0], &text[ls[4].0..]);
    let e = refused(read_store_file(dropped.as_bytes()), Defect::SequenceGap);
    assert_eq!(e.offset, ls[3].0);
    // A repeated command line.
    let repeated = insert_line(&text, 4, ls[3].1);
    let e = refused(read_store_file(repeated.as_bytes()), Defect::SequenceGap);
    assert_eq!(e.offset, ls[4].0);
    // The first command must be number 1 from the genesis head.
    let late = print_store_file(&header(), None, &commands[1..]).unwrap();
    let e = refused(read_store_file(late.as_bytes()), Defect::SequenceGap);
    assert_eq!(e.offset, ls[1].0);
}

#[test]
fn unknown_forms_second_headers_and_malformed_lines_are_refused() {
    let (text, _) = inline_store();
    let ls = lines(&text);

    let damaged = insert_line(&text, 3, "(frob {:x 1})");
    let e = refused(read_store_file(damaged.as_bytes()), Defect::UnknownForm);
    assert_eq!(e.offset, ls[3].0);
    assert!(e.message.contains("frob"), "{e}");

    let damaged = insert_line(&text, 3, ls[0].1);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::DuplicateHeader);
    assert_eq!(e.offset, ls[3].0);
    // A sidecar header in a store file is a second header too.
    let log_header = print_log_header(&LogHeader {
        store: STORE_ID.into(),
        base: genesis_head(STORE_ID),
        seq: 0,
    });
    let damaged = insert_line(&text, 3, log_header.trim_end());
    let e = refused(read_store_file(damaged.as_bytes()), Defect::DuplicateHeader);
    assert_eq!(e.offset, ls[3].0);

    // Newline-terminated lines that are not one printed form.
    for junk in [
        "",
        " ",
        "; a comment",
        "42",
        "{:a 1}",
        "(command",
        "(command {:seq 1})",
        "not edn at all )",
    ] {
        let damaged = insert_line(&text, 3, junk);
        let e = refused(read_store_file(damaged.as_bytes()), Defect::InvalidForm);
        in_line(&e, &damaged, 3);
    }
    // Two forms on one line, extra whitespace, a keyword in exact JSON.
    let two = format!("{} {}", ls[3].1, ls[4].1);
    let damaged = replace_line(&replace_line(&text, 3, &two), 4, ls[5].1);
    refused(read_store_file(damaged.as_bytes()), Defect::InvalidForm);
    let spaced = ls[3].1.replacen("(command {", "(command  {", 1);
    let damaged = replace_line(&text, 3, &spaced);
    refused(read_store_file(damaged.as_bytes()), Defect::InvalidForm);
    let trailing = format!("{} ", ls[3].1);
    let damaged = replace_line(&text, 3, &trailing);
    refused(read_store_file(damaged.as_bytes()), Defect::InvalidForm);
    let crlf = format!("{}\r", ls[3].1);
    let damaged = replace_line(&text, 3, &crlf);
    refused(read_store_file(damaged.as_bytes()), Defect::InvalidForm);
    // Not UTF-8.
    let mut bytes = text.clone().into_bytes();
    bytes[ls[3].0 + 20] = 0xFF;
    let e = refused(read_store_file(&bytes), Defect::InvalidForm);
    in_line(&e, &text, 3);
}

#[test]
fn a_snapshot_that_disagrees_with_its_records_is_refused() {
    let (text, snapshot, _) = compressed_store(4);
    let ls = lines(&text);
    let n = snapshot.base.records.len();
    let snap = 1 + n;
    assert!(ls[snap].1.starts_with("(snapshot "));

    // The record count.
    let line = ls[snap].1.replacen(
        &format!(":records {n} "),
        &format!(":records {} ", n + 1),
        1,
    );
    assert_ne!(line, ls[snap].1);
    let damaged = replace_line(&text, snap, &line);
    let e = refused(
        read_store_file(damaged.as_bytes()),
        Defect::SnapshotMismatch,
    );
    assert_eq!(e.offset, ls[snap].0);
    // A record line removed.
    let dropped = format!("{}{}", &text[..ls[2].0], &text[ls[3].0..]);
    let e = refused(
        read_store_file(dropped.as_bytes()),
        Defect::SnapshotMismatch,
    );
    assert_eq!(e.offset, ls[snap].0 - (ls[3].0 - ls[2].0));

    // The digest.
    let digest = snapshot.digest().unwrap();
    let line = ls[snap].1.replacen(&digest, &"0".repeat(64), 1);
    assert_ne!(line, ls[snap].1);
    let damaged = replace_line(&text, snap, &line);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::BadDigest);
    assert_eq!(e.offset, ls[snap].0);
    // The digest covers the clock, the head, the sequence number and the
    // records in file order.
    let lamport = snapshot.base.clock.lamport;
    for (from, to) in [
        (
            format!("\"lamport\" {lamport} "),
            format!("\"lamport\" {} ", lamport + 1),
        ),
        (":seq 4 ".to_string(), ":seq 5 ".to_string()),
        (snapshot.head.clone(), "1".repeat(64)),
    ] {
        let line = ls[snap].1.replacen(&from, &to, 1);
        assert_ne!(line, ls[snap].1, "{from}");
        let damaged = replace_line(&text, snap, &line);
        let e = read_store_file(damaged.as_bytes()).unwrap_err();
        assert_eq!(e.defect, Defect::BadDigest, "{from}: {e}");
    }
    // Records out of order.
    let swapped = replace_line(&replace_line(&text, 1, ls[2].1), 2, ls[1].1);
    let e = refused(read_store_file(swapped.as_bytes()), Defect::InvalidForm);
    assert_eq!(e.offset, ls[1].0 + ls[2].1.len() + 1);
    // A changed record.
    let line = ls[1]
        .1
        .replacen("\"tombstoned\" false", "\"tombstoned\" true", 1);
    assert_ne!(line, ls[1].1);
    let damaged = replace_line(&text, 1, &line);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::BadDigest);
    assert_eq!(e.offset, lines(&damaged)[snap].0);
    // An unknown field inside a record's node.
    let line = ls[1].1.replacen("\"node\" {", "\"node\" {\"extra\" 1 ", 1);
    assert_ne!(line, ls[1].1);
    let damaged = replace_line(&text, 1, &line);
    let e = refused(read_store_file(damaged.as_bytes()), Defect::InvalidForm);
    in_line(&e, &damaged, 1);

    // Records with no snapshot.
    let cut = &text[..ls[snap].0];
    let e = refused(read_store_file(cut.as_bytes()), Defect::MissingSnapshot);
    assert_eq!(e.offset, cut.len());
    // Even when the bytes after them look like a torn tail.
    let torn = &text[..ls[snap].0 + 9];
    let e = refused(read_store_file(torn.as_bytes()), Defect::MissingSnapshot);
    assert_eq!(e.offset, ls[snap].0);
}

#[test]
fn forms_out_of_place_are_refused() {
    let (text, snapshot, rest) = compressed_store(4);
    let ls = lines(&text);
    let snap = 1 + snapshot.base.records.len();
    let command = ls[snap + 1].1;

    // A command placed before the snapshot.
    let moved = insert_line(&text, snap, command);
    let e = refused(read_store_file(moved.as_bytes()), Defect::MisplacedForm);
    assert_eq!(e.offset, ls[snap].0);
    // With no records between them, the snapshot is the form out of place.
    let empty = Snapshot {
        head: genesis_head(STORE_ID),
        seq: 0,
        base: BaseState::default(),
    };
    let first = chain(&genesis_head(STORE_ID), 0, &history()[..1]);
    let text0 = format!(
        "{}{}{}",
        print_store_header(&header()),
        print_command(&first[0]).unwrap(),
        print_snapshot(&empty).unwrap()
    );
    let e = refused(read_store_file(text0.as_bytes()), Defect::MisplacedForm);
    assert_eq!(e.offset, lines(&text0)[2].0);

    // A record after the snapshot, a record after a command, a second
    // snapshot.
    let moved = insert_line(&text, snap + 1, ls[1].1);
    let e = refused(read_store_file(moved.as_bytes()), Defect::MisplacedForm);
    assert_eq!(e.offset, ls[snap + 1].0);
    let moved = format!("{text}{}\n", ls[1].1);
    let e = refused(read_store_file(moved.as_bytes()), Defect::MisplacedForm);
    assert_eq!(e.offset, text.len());
    let moved = insert_line(&text, snap + 1, ls[snap].1);
    let e = refused(read_store_file(moved.as_bytes()), Defect::MisplacedForm);
    assert_eq!(e.offset, ls[snap + 1].0);

    // A snapshot at sequence number 0 carries the genesis head.
    let wrong = Snapshot {
        head: "2".repeat(64),
        ..empty
    };
    let text0 = print_store_file(&header(), Some(&wrong), &[]).unwrap();
    refused(read_store_file(text0.as_bytes()), Defect::SnapshotMismatch);

    // A sidecar holds commands only.
    let log_header = LogHeader {
        store: STORE_ID.into(),
        base: snapshot.head.clone(),
        seq: 4,
    };
    let log = print_sidecar(&log_header, &rest).unwrap();
    for (i, stray) in [(1, ls[1].1), (2, ls[snap].1)] {
        let damaged = insert_line(&log, i, stray);
        let e = read_sidecar(damaged.as_bytes()).unwrap_err();
        assert_eq!(e.defect, Defect::MisplacedForm);
        assert_eq!((e.file, e.offset), (FileKind::Sidecar, lines(&log)[i].0));
    }
    let damaged = insert_line(&log, 1, lines(&log)[0].1);
    let e = read_sidecar(damaged.as_bytes()).unwrap_err();
    assert_eq!(e.defect, Defect::DuplicateHeader);
}

#[test]
fn a_sidecar_for_another_store_or_another_head_is_refused() {
    let (_, commands) = inline_store();
    let store = print_store_file(&header(), None, &commands[..3]).unwrap();
    let log_header = LogHeader {
        store: STORE_ID.into(),
        base: commands[2].digest(),
        seq: 3,
    };
    let log = print_sidecar(&log_header, &commands[3..]).unwrap();
    read_store(store.as_bytes(), Some(log.as_bytes())).unwrap();

    // Another store id. The log is valid on its own.
    let other = print_sidecar(
        &LogHeader {
            store: "another-store".into(),
            ..log_header.clone()
        },
        &commands[3..],
    )
    .unwrap();
    read_sidecar(other.as_bytes()).unwrap();
    let e = read_store(store.as_bytes(), Some(other.as_bytes())).unwrap_err();
    assert_eq!(e.defect, Defect::SidecarStore);
    assert_eq!((e.file, e.offset), (FileKind::Sidecar, 0));
    assert!(e.to_string().contains("sidecar file, byte 0"), "{e}");

    // A base that is not the store head: the store file has moved on, or
    // has lost a command.
    for n in [2, 4] {
        let moved = print_store_file(&header(), None, &commands[..n]).unwrap();
        let e = read_store(moved.as_bytes(), Some(log.as_bytes())).unwrap_err();
        assert_eq!(e.defect, Defect::SidecarBase, "{n}");
        assert_eq!((e.file, e.offset), (FileKind::Sidecar, 0));
    }
    // The right head with the wrong sequence number.
    let off = print_sidecar(
        &LogHeader {
            seq: 4,
            ..log_header.clone()
        },
        &chain(&commands[2].digest(), 4, &history()[3..]),
    )
    .unwrap();
    let e = read_store(store.as_bytes(), Some(off.as_bytes())).unwrap_err();
    assert_eq!(e.defect, Defect::SidecarBase);

    // Already folded: the store file was compressed over the sidecar's
    // commands and the sidecar was not removed. Reported, not refused, and
    // its commands are not counted twice.
    let batches = history();
    let folded = Snapshot {
        head: commands[5].digest(),
        seq: 6,
        base: base_after(&batches),
    };
    let compressed = print_store_file(&header(), Some(&folded), &[]).unwrap();
    let content = read_store(compressed.as_bytes(), Some(log.as_bytes())).unwrap();
    let Sidecar::Folded(left) = &content.sidecar else {
        panic!("expected a folded sidecar, got {:?}", content.sidecar)
    };
    assert_eq!(left.commands, commands[3..]);
    assert_eq!(content.commands().count(), 0);
    assert_eq!((content.seq(), content.head()), (6, commands[5].digest()));
    assert_eq!(content.base(), folded.base);
    // A sidecar that ends anywhere else is not folded.
    let short = print_sidecar(&log_header, &commands[3..5]).unwrap();
    let e = read_store(compressed.as_bytes(), Some(short.as_bytes())).unwrap_err();
    assert_eq!(e.defect, Defect::SidecarBase);
    // A defect inside the sidecar is reported in the sidecar.
    let ls = lines(&log);
    let damaged = format!("{}{}", &log[..ls[1].0], &log[ls[2].0..]);
    let e = read_store(store.as_bytes(), Some(damaged.as_bytes())).unwrap_err();
    assert_eq!(e.defect, Defect::SequenceGap);
    assert_eq!((e.file, e.offset), (FileKind::Sidecar, ls[1].0));

    // A sidecar is read whatever the header's `:log` says, and a torn
    // tail in it is classified like the store file's.
    let torn = &log[..log.len() - 5];
    let content = read_store(store.as_bytes(), Some(torn.as_bytes())).unwrap();
    let Sidecar::Live(live) = &content.sidecar else {
        panic!("expected a live sidecar")
    };
    assert_eq!(live.tail, Tail::Torn { offset: ls[3].0 });
    assert_eq!(content.seq(), 5);
}

// ------------------------------------------------------------------ limits

fn comment(lamport: u64, body: String) -> Iota {
    Iota {
        lamport,
        replica: ReplicaId::new("r1"),
        at: 1_000,
        ns: Namespace::new("work"),
        target: NodeId::from_bytes([7; 32]),
        by: None,
        op: Op::Comment { body },
    }
}

#[test]
fn a_form_over_the_reader_limits_is_refused() {
    // One command line over 16 MiB.
    let big = Command {
        seq: 1,
        parent: genesis_head(STORE_ID),
        events: vec![comment(1, "x".repeat(16 * 1024 * 1024))],
    };
    let e = print_command_checked(&big).unwrap_err();
    assert_eq!(e.defect, Defect::FormLimit, "{e}");
    let line = print_command(&big).unwrap();
    assert!(line.len() > 16 * 1024 * 1024);
    let text = format!("{}{line}", print_store_header(&header()));
    let e = refused(read_store_file(text.as_bytes()), Defect::FormLimit);
    assert_eq!(e.offset, print_store_header(&header()).len());
    assert!(matches!(
        read_form(line.trim_end().as_bytes()),
        Err(e) if e.defect == Defect::FormLimit
    ));

    // One form nested deeper than 128 levels.
    let mut deep = json!(1);
    for _ in 0..200 {
        deep = json!([deep]);
    }
    let nested = Command {
        seq: 1,
        parent: genesis_head(STORE_ID),
        events: vec![Iota {
            op: Op::Set {
                field: "deep".into(),
                value: deep,
            },
            ..comment(1, String::new())
        }],
    };
    let e = print_command_checked(&nested).unwrap_err();
    assert_eq!(e.defect, Defect::FormLimit, "{e}");
    let text = format!(
        "{}{}",
        print_store_header(&header()),
        print_command(&nested).unwrap()
    );
    refused(read_store_file(text.as_bytes()), Defect::FormLimit);
}

#[test]
fn a_file_over_16_mib_of_small_forms_is_accepted() {
    let body = "y".repeat(512 * 1024);
    let batches: Vec<Vec<Iota>> = (1..=36).map(|i| vec![comment(i, body.clone())]).collect();
    let commands = chain(&genesis_head(STORE_ID), 0, &batches);
    let text = print_store_file(&header(), None, &commands).unwrap();
    assert!(text.len() > 16 * 1024 * 1024, "{}", text.len());
    assert!(lines(&text).iter().all(|(_, l)| l.len() < 1024 * 1024));
    let read = read_store_file(text.as_bytes()).unwrap();
    assert_eq!(read.commands.len(), 36);
    assert_eq!(read.seq(), 36);
    assert_eq!(read.tail, Tail::Clean);
    // The same content as a sidecar.
    let log = print_sidecar(
        &LogHeader {
            store: STORE_ID.into(),
            base: genesis_head(STORE_ID),
            seq: 0,
        },
        &commands,
    )
    .unwrap();
    let empty = print_store_header(&header());
    let content = read_store(empty.as_bytes(), Some(log.as_bytes())).unwrap();
    assert_eq!(content.seq(), 36);
}

#[test]
fn read_back_check_refuses_what_the_event_form_cannot_carry() {
    let set = |value| Iota {
        op: Op::Set {
            field: "n".into(),
            value,
        },
        ..comment(1, String::new())
    };
    let command = |value| Command {
        seq: 1,
        parent: genesis_head(STORE_ID),
        events: vec![set(value)],
    };
    // The largest i64 is carried exactly.
    let ok = command(json!(i64::MAX));
    let line = print_command_checked(&ok).unwrap();
    assert_eq!(
        read_form(line.trim_end().as_bytes()).unwrap(),
        Form::Command(ok)
    );
    // An integer above i64::MAX has no EDN form.
    for value in [
        json!(i64::MAX as u64 + 1),
        json!(u64::MAX),
        json!({"nested": [1, u64::MAX]}),
    ] {
        let e = print_command_checked(&command(value)).unwrap_err();
        assert_eq!(e.defect, Defect::Unrepresentable, "{e}");
        assert!(e.message.contains("i64"), "{e}");
    }
    // Floats, negative numbers and awkward strings survive.
    for value in [
        json!(-1),
        json!(0.1),
        json!(1e300),
        json!(-2.5e-7),
        json!("a\u{0}b\u{7f}\u{2028}\r\n"),
        json!({"": {"k\n": [[], {}]}}),
    ] {
        let c = command(value);
        let line = print_command_checked(&c).unwrap();
        assert_eq!(line.matches('\n').count(), 1);
        assert_eq!(
            read_form(line.trim_end().as_bytes()).unwrap(),
            Form::Command(c)
        );
    }
}

// ------------------------------------------------------------ neighbours

#[test]
fn document_readers_refuse_a_store_file_by_its_format() {
    let (inline, _) = inline_store();
    let (compressed, ..) = compressed_store(4);
    let header_only = print_store_header(&header());
    let log = print_log_header(&LogHeader {
        store: STORE_ID.into(),
        base: genesis_head(STORE_ID),
        seq: 0,
    });
    let catalog = AppCatalog::embedded();
    for (text, format) in [
        (&inline, STORE_FORMAT),
        (&compressed, STORE_FORMAT),
        (&header_only, STORE_FORMAT),
        (&log, "pim/store-log"),
    ] {
        let ds = pim_document::validate(text.as_bytes(), &catalog);
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(ds[0].code, Code::UnknownFormat);
        assert!(ds[0].message.contains(format), "{}", ds[0].message);
        assert_eq!(ds[0].line_col(), Some((1, 15)));
        let d = pim_document::read_instance(text.as_bytes()).unwrap_err();
        assert_eq!(d.code, Code::UnknownFormat);
        let ds = pim_document::compile_definition(text.as_bytes(), &catalog).unwrap_err();
        assert_eq!(ds[0].code, Code::UnknownFormat);
        let ds = pim_document::compile_app_definition(text.as_bytes()).unwrap_err();
        assert_eq!(ds[0].code, Code::UnknownFormat);
    }
    // And the store reader refuses a document.
    let doc = "(pim {:format :pim/document :version 1 :role :definition})\n";
    refused(read_store_file(doc.as_bytes()), Defect::UnknownFormat);
    // A document is still read as a document.
    let ds = pim_document::validate(doc.as_bytes(), &catalog);
    assert!(ds.iter().all(|d| d.code != Code::UnknownFormat), "{ds:?}");
}

#[test]
fn file_names() {
    let store = Path::new("/tmp/work/notes.edn");
    check_store_name(store).unwrap();
    assert_eq!(sidecar_path(store), Path::new("/tmp/work/notes-log.edn"));
    assert_eq!(lock_path(store), Path::new("/tmp/work/notes.edn.lock"));
    for bad in [
        "/tmp/work/notes-log.edn",
        "/tmp/work/notes",
        "/tmp/.edn",
        "x.pim",
    ] {
        let e = check_store_name(Path::new(bad)).unwrap_err();
        assert_eq!(e.defect, Defect::BadName, "{bad}");
    }
    check_store_name(Path::new("a-log.b.edn")).unwrap();
}
