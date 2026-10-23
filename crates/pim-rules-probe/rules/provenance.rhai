// provenance.toml's rules as a rhai script, loaded at runtime.
//
// Input: `nodes` (array of #{name, kind, status, pre_status, props, labels,
// refs}) and `edges` (array of #{id, from, to, ty, confidence}) where
// `confidence` is the raw JSON value (() when absent). Output of
// `violations`: array of [rule, subject]. Output of `derive`: map
// claim -> [best_support, best_refute] in thousandths (() when none).

fn KINDS() { ["claim", "source", "evidence"] }
fn REQUIRED() { #{ claim: "statement", source: "title", evidence: "summary" } }
fn STATUSES() { #{
    claim: ["proposed", "accepted", "contested", "retracted"],
    source: ["open", "closed"],
    evidence: ["open", "closed"]
} }
fn TRANSITIONS() { #{
    claim: #{
        proposed: ["accepted", "contested", "retracted"],
        accepted: ["contested", "retracted"],
        contested: ["accepted", "retracted"],
        retracted: ["proposed"]
    }
} }
fn EDGE_FROM() { #{
    supports: ["evidence", "claim"], refutes: ["evidence", "claim"],
    cites: ["claim", "evidence"], "derived-from": ["claim"]
} }
fn EDGE_TO() { #{
    supports: ["claim"], refutes: ["claim"], cites: ["source"], "derived-from": ["claim"]
} }
fn NEEDS_CONF() { ["supports", "refutes"] }
fn SETS() { #{
    evidence: #{ values: ["observation", "experiment", "measurement", "citation", "testimony", "inference"],
                 applies: ["evidence"], exclusive: true },
    source: #{ values: ["paper", "web", "code", "dataset", "conversation"],
               applies: ["source"], exclusive: true }
} }

fn millis(c) {
    if type_of(c) == "f64" { (c * 1000.0).round().to_int() }
    else if type_of(c) == "i64" { c * 1000 }
    else { () }
}

fn best(edges, claim, ty) {
    let m = ();
    for e in edges {
        if e.to == claim && e.ty == ty {
            let x = millis(e.confidence);
            if x != () && (m == () || x > m) { m = x; }
        }
    }
    m
}

fn violations(nodes, edges) {
    let out = [];
    let kind_of = #{};
    let refs = #{};
    for n in nodes { kind_of[n.name] = n.kind; refs[n.name] = n.refs; }

    for n in nodes {
        // P1, P2
        if !(n.kind in KINDS()) { out.push(["P1", n.name]); continue; }
        if !(REQUIRED()[n.kind] in n.props) { out.push(["P2", n.name]); }
        // P5
        if !(n.status in STATUSES()[n.kind]) { out.push(["P5", n.name]); }
        else if n.kind in TRANSITIONS() && n.pre_status != n.status {
            let rows = TRANSITIONS()[n.kind];
            if !(n.pre_status in rows) || !(n.status in rows[n.pre_status]) {
                out.push(["P5", n.name]);
            }
        }
        // P10
        let seen = #{};
        for l in n.labels {
            let set = l[0];
            if !(set in SETS()) { continue; }
            let spec = SETS()[set];
            if !(l[1] in spec.values) || !(n.kind in spec.applies) { out.push(["P10", n.name]); }
            if spec.exclusive && set in seen && seen[set] != l[1] { out.push(["P10", n.name]); }
            seen[set] = l[1];
        }
        // P8
        if n.kind == "claim" && n.status == "accepted" {
            let s = best(edges, n.name, "supports");
            let r = best(edges, n.name, "refutes");
            if s == () || s < 700 || (r != () && r > s) { out.push(["P8", n.name]); }
        }
    }

    let derived = #{};
    for e in edges {
        // P3C, P3B
        if !(e.ty in EDGE_FROM()) { out.push(["P3C", e.id]); continue; }
        if kind_of[e.from] in KINDS() && !(kind_of[e.from] in EDGE_FROM()[e.ty]) { out.push(["P3B", e.id]); }
        if kind_of[e.to] in KINDS() && !(kind_of[e.to] in EDGE_TO()[e.ty]) { out.push(["P3B", e.id]); }
        // P3, P4
        if e.ty in NEEDS_CONF() {
            if e.confidence == () { out.push(["P3", e.id]); }
            else {
                let m = millis(e.confidence);
                if m == () || m < 0 || m > 1000 { out.push(["P4", e.id]); }
            }
        }
        // P6
        if e.ty == "cites" && kind_of[e.to] == "source" && refs[e.to] == 0 { out.push(["P6", e.id]); }
        // P7
        if e.ty == "supports" {
            for f in edges {
                if f.ty == "refutes" && f.from == e.from && f.to == e.to {
                    out.push(["P7", `${e.from}->${e.to}`]);
                }
            }
        }
        if e.ty == "derived-from" {
            if !(e.from in derived) { derived[e.from] = []; }
            derived[e.from].push(e.to);
        }
    }

    // P11: DFS from every node over derived-from
    for start in derived.keys() {
        let stack = [] + derived[start];
        let seen = #{};
        while stack.len() > 0 {
            let cur = stack.pop();
            if cur == start { out.push(["P11", start]); break; }
            if cur in seen { continue; }
            seen[cur] = true;
            if cur in derived { stack += derived[cur]; }
        }
    }
    out
}

fn derive(nodes, edges) {
    let out = #{};
    for n in nodes {
        if n.kind == "claim" {
            out[n.name] = [best(edges, n.name, "supports"), best(edges, n.name, "refutes")];
        }
    }
    out
}
