# How agents review a persuasive Markdown essay

A human author asks for an editorial review of a two-part essay for first-time release maintainers. The essay argues that the person who approves a release should name the revision they reviewed. Part one tells a release story. Part two recommends a change to the approval process. The author wants an HTML reading copy once the text is ready. The handoffs below use illustrative revisions and findings. [Process definition](prosevoice.edn) · [Run guide](README.md)

![UML activity diagram showing editorial preflight, draft and conformance, independent readings, READY and the human author’s decision](prosevoice.svg)

Each task carries an assignment in `:instructions` and describes its handoffs in `:inputs` and `:outputs`. The orchestrator resolves references, prepares required inputs and records actual outputs on the producing attempt. It can pass reports by reference when the recipient can open them. The orchestrator checks these field descriptions. PIM routes on the recorded `route` and reads approved outputs from their named tasks. The essay, reader responses and author decision belong to the run.

## Establish the writer’s authority and check the draft

### The editor agent runs `preflight`

The editor resolves VOICE and AUDIENCE guidance, confirms persuasive intent, orders the two source files and records edit authority in `brief`. The `preflight` task links to the helper at a pinned commit. The editor runs it from the upstream skill so it can find the project guidance and skill resources. The editor supplies the actual resolved `voice` and `audience` for this run, resolves sidecar paths from the primary part and extracts `persona` for the cold reader. A frontmatter audience override changes the persona alone.

Suppose the author owns the opening story, protects its phrase “I signed the wrong revision,” and authorizes the writer to draft the closing paragraph. Protected wording stays verbatim in both author and agent prose unless the author directs a specific change. The same protection covers verdicts, analogies and deliberate hedges. The editor hands those instructions, the audience persona and the ordered parts to the writer.

Missing required guidance goes back to the author for resolution before the writer proceeds.

### The writer agent runs `draft`

The voice-stylist and readability-critic read the text against the guidance, the footnoter checks support for factual claims, then grammar checks cover the resulting prose. For an explicit draft review the copy-editor also reads the draft.

Before presenting the newly drafted paragraph, the writer can clean its voice and readability within the grant. On-edit review reports findings. An exact de-jargon table replacement must be grammatical in context. A body spelling repair needs one Harper suggestion, an exact span match and a check against the dictionary and protected language. Figure text and frontmatter receive findings only. The writer proposes footnotes for author prose and can add them to prose written by the agent this turn. A proposal to rephrase the author’s opening goes into findings. The writer records `revision = release-essay/v1` for the ordered Markdown parts and hands that revision and its evidence to the conformance reviewer.

### The conformance reviewer agent checks the identified revision

At `conformance`, this agent checks the draft against the resolved voice, audience, protected language and citation guidance.

Suppose v1 paraphrases the protected sentence. The reviewer cites its location and returns `{"route":"revise"}`. The orchestrator agent completes `conformance-gate` (“Can substantive review begin?”), which accepts `pass` or `revise` and defaults to `revise`.

At `correct` the writer agent restores the author’s exact wording within the grant and identifies `release-essay/v2`.

This run ends at `incomplete` with outcome `exception`.

The orchestrator agent starts a fresh run for v2, beginning with preflight. Once v2 conforms, the conformance reviewer returns `{"route":"pass"}`.

## Give each reader the material their judgment needs

### The reviewer agent compiles `review` findings

The fact-checker tests accuracy and citation support. The provenance agent traces where a claim came from and whether the target reader can verify it. A report-only grammar pass and copy-editing findings accompany the readability assessment.

In v2 the cited incident record supports the opening story, but the reviewer flags “approval” in part two because the essay uses that word for both a technical check and a person’s decision. The handoff preserves each finding and its passage for the author.

### The independent reader agent owns `red-team`

The orchestrator agent gives the red-team reader both parts in order to challenge the argument. Separately, the cold-read agent receives *only* the ordered essay and the target-reader persona. It can answer “What am I supposed to do?” without seeing drafting history, prior findings or VOICE instructions.

Here the red team asks who owns a release after the named revision changes. The cold reader answers, “A green test run approves the replacement.” The independent reader returns both observations so the author can see the difference between an objection and a reader’s interpretation.

### The argument editor agent runs `premise-pair`

The `premise-pair` task references `file:premise_fingerprint.py`, which sits beside the EDN. The argument editor runs `uv run premise_fingerprint.py PART.md --json` from that directory for each part in order, using the path to the essay part. It checks those fingerprints against both saved responses. Reuse requires both sidecars to cover the same parts with matching fingerprints and no request for a fresh pass.

Here one sidecar covers only part one. The orchestrator agent supplies the curmudgeon with the ordered essay, fingerprints and sidecar path. The curmudgeon writes a counter-essay arguing that naming a revision adds paperwork. The steelman-response agent reads the essay and counter-essay, weighs the competing evidence point by point, names the objections that survive and recommends specific revisions or research.

Each specialist writes its own sidecar. The argument editor opens both, verifies the recorded premise and ordered part fingerprints, and checks that the adjudication addresses this counter-essay. A reordered part or malformed record triggers a fresh pair. The `pair_report` identifies the artifacts, whether they were reused and what each reader concluded.

The bundled helper uses only the Python standard library. It is copied verbatim from James Dixson’s `blog-voice` repository at commit `a023f896716f2abe6813167b0bfce3dc5164dda1`. [Local helper](premise_fingerprint.py) · [MIT license](premise_fingerprint.LICENSE) · [Pinned source](https://github.com/dixson3/blog-voice/blob/a023f896716f2abe6813167b0bfce3dc5164dda1/skills/pv-prosevoice/scripts/premise_fingerprint.py)

### The editor agent completes `ready`

The editor checks every part for unresolved sources and checks selections for any explicitly planned visuals. This essay has no planned visuals. An outstanding `[needs-source]` requires a source, an authorized change to the claim or an explicit, reported author override.

The editor collects the final voice, readability, fact, provenance, footnote, argument and reader checks, rechecks the premise pair as applicable, and runs grammar and copy-editing against the resulting text. It inspects the citations and reports skipped checks and unresolved findings. A passing mechanical check establishes neither factual accuracy nor author approval.

The `ready_report` gives the author the competing readings, source exceptions, visual selections, limitations and outstanding findings for the pinned text. Any proposed edit to that text goes through a fresh run so the revision approved at `decision` can still be retrieved from `draft`.

## The author decides whether the essay is ready

At `decision`, the **human author** decides whether this precise Markdown revision is ready for the requested format and records dispositions for the remaining findings. The editor cannot accept a change to protected wording for the author.

The orchestrator agent records the choice and a string `decision_record`, then completes `decision-gate` (“Is this revision approved?”). The available routes are `approve` and `revise`, with `revise` as the default.

### Request revision

For v2, the author records “Keep the opening. In the closing paragraph, say who must approve a replacement revision.” At `rework` the writer agent records those dispositions, makes the authorized change and identifies the ordered parts of `release-essay/v3`. This run ends at `revision-required` with outcome `exception`. The orchestrator agent begins a fresh run at preflight and checks the new revision, including its premise fingerprints.

### Approve

After the v3 review, the author accepts the closing clarification, keeps the opening and records `{"route":"approve","decision_record":"editorial-decisions/v3"}`.

The `approved` end records `succeeded` and exposes `revision = release-essay/v3` from `draft` and `decision_record = editorial-decisions/v3` from `decision`. After approval, the orchestrator can export the Markdown to the requested HTML. It opens the rendered artifact, checks every part in reading order, and inspects headings, citations, links, images, captions and layout. It records any rendering limitations and retains the Markdown and editable visual sources.

## Skill source

The `pv-prosevoice` skill defines bounded write authority, the DRAFT, REVIEW and READY checks, the cold reader’s input and the premise-gated curmudgeon/steelman pair. The EDN groups these specialists under its named executor roles. It gives the author one formal decision task after READY. Any earlier consent to edit or override a source finding applies only to that request. [Bounded write authority](https://github.com/dixson3/blog-voice/blob/a023f896716f2abe6813167b0bfce3dc5164dda1/skills/pv-prosevoice/SKILL.md#bounded-write-authority) · [Editorial gates](https://github.com/dixson3/blog-voice/blob/a023f896716f2abe6813167b0bfce3dc5164dda1/skills/pv-prosevoice/SKILL.md#gates) · [Premise-gated pair](https://github.com/dixson3/blog-voice/blob/a023f896716f2abe6813167b0bfce3dc5164dda1/skills/pv-prosevoice/SKILL.md#premise-gated-pair)

## Full process definition

[prosevoice.edn](prosevoice.edn)

```clojure
(pim
  {:format :pim/document :version 1 :role :definition :id "prosevoice"}
  (namespace reviews {:app process}
    (process prosevoice
      {:title
        "Agents review one persuasive Markdown essay revision for an
        author decision"}
      (start begin)

      (task preflight
        {:title
          "Editor agent resolves voice and audience guidance, persuasive
          intent, essay parts and edit authority"
         :executor {:kind :agent :role "editor"}
         :instructions
          "Run the skill preflight for the essay project. Resolve usable
          VOICE and AUDIENCE contents independently and optional
          ILLUSTRATIONS guidance. If either required guide is missing or
          an unfilled template, identify the missing material and wait
          for the author. Confirm that the request concerns a persuasive
          essay, its intended reader and decision, its requested format
          and its ordered Markdown sources. An idea needs an explicit
          drafting request. Convert other formats to Markdown with the
          original preserved and note extraction losses. Exclude
          sidecars and exports from the parts. Use the essay audience
          override for the persona alone. Identify author-owned,
          current-turn writer-authored and uncertain spans, protected
          verdicts, analogies and deliberate hedges, allowed edits, and
          any agreed visual work. Resolve artifact paths using the
          primary part. Hand off the resolved contents and paths, scope,
          authority and any limitations."
         :inputs
          {:request
            {:type :string :required true
             :description
              "Author request, selected sources or source material,
              reading order, intended use and stated permissions."}
           :project
            {:type :string :required true
             :description
              "Project location for resolving guidance, tools and
              artifact paths."}}
         :outputs
          {:brief
            {:type :string :required true
             :description
              "Editorial brief containing intent, audience and voice
              guidance, ordered working sources, protected spans,
              grants, requested format and artifact locations."}
           :voice
            {:type :string :required true
             :description
              "Resolved usable VOICE guidance for this run, as contents
              or a pinned reference."}
           :audience
            {:type :string :required true
             :description
              "Resolved usable AUDIENCE guidance for this run, as
              contents or a pinned reference."}
           :persona
            {:type :string :required true
             :description
              "Standalone target-reader description for delegation
              to a fresh reader."}}})

      (task draft
        {:title
          "Writer agent identifies the ordered Markdown parts and
          applies DRAFT voice, readability, source and grammar checks"
         :executor {:kind :agent :role "writer"}
         :instructions
          "Recheck the required guidance for DRAFT. Have the voice
          stylist quote passages that miss the register or repeat an
          unwanted cadence and mark language the author protects. In
          parallel have the readability critic locate dense sentences,
          repetitive beats, buried claims and breaks between parts. Then
          have the footnoter match load-bearing facts to verifiable
          sources, propose GFM markers and definitions under ## Notes,
          and flag unsupported claims with [needs-source]. Use supplied
          research on edit and search as needed on an explicit review.
          Propose footnotes as a batch for author prose. Apply them
          directly only to prose the agent wrote this turn or with
          authorization. On edit, report findings. Before showing new
          text, clean voice and readability only in spans authored or
          rewritten by the agent this turn. An exact, grammatical
          de-jargon substitution may be applied within scope. Preserve
          protected wording even in agent prose, and submit meaning
          changes and uncertain authorship for decision. Run Harper with
          the resolved dialect, dictionary and ignores after citation
          work. An automatic spelling repair requires body prose, one
          suggestion, an exact span match and no dictionary or protected
          match. Treat frontmatter, figure text and fenced prose as
          report-only. For explicit or pre-surface review, ask the
          copy-editor to check agreement, punctuation, boundaries and
          consistency even when Harper is unavailable. Verify Markdown
          after authorized edits, identify omissions and pin the
          resulting ordered text."
         :inputs
          {:brief
            {:type :string :required true
             :description
              "Preflight brief with ordered Markdown sources, guidance,
              permissions and report paths."}
           :voice
            {:type :string :required true
             :description
              "Resolved VOICE guidance from preflight for this essay."}
           :audience
            {:type :string :required true
             :description
              "Resolved AUDIENCE guidance from preflight for this
              essay."}
           :research
            {:type :string :required false
             :description
              "Available sources, notes and research locations."}}
         :outputs
          {:revision
            {:type :string :required true
             :description
              "Immutable reference resolving to the exact ordered
              Markdown parts after DRAFT."}
           :draft_report
            {:type :string :required true
             :description
              "Passage-level findings, sources, applied edits,
              proposed changes and checks skipped."}}})

      (task conformance
        {:title
          "Conformance reviewer agent checks the draft against resolved
          voice, audience, protected language and citation guidance"
         :executor {:kind :agent :role "conformance-reviewer"}
         :instructions
          "Compare each pinned part and the joined reading order with
          the DRAFT brief and report. Check protected wording against
          the author baseline, verify attribution and edit scope for
          changed spans, and examine diction, audience fit, footnote
          markers, definitions and flagged gaps. Distinguish an
          identified source issue for REVIEW from a fabricated or
          missing account of evidence. Record each material departure
          with the part, quoted span, governing instruction and
          correction needed. Return pass when DRAFT conforms and
          substantive review can begin. Return revise for an unmet
          precondition, unauthorized change or unverified material
          conformance. Give the orchestrator the route for
          conformance-gate."
         :inputs
          {:brief
            {:type :string :required true
             :description
              "Resolved guidance, protection and permissions with the
              source baseline."}
           :revision
            {:type :string :required true
             :description "Ordered text pinned by draft."}
           :draft_report
            {:type :string :required true
             :description
              "Checks, edits and findings recorded for that revision."}}
         :outputs
          {:route
            {:type :string :required true
             :description "Gateway choice, either pass or revise."}
           :conformance_report
            {:type :string :required true
             :description
              "Revision-specific evidence for the route and
              actionable departures, if any."}}})

      (exclusive-gateway conformance-gate
        {:title "Can substantive review begin?"
         :outcomes [:pass :revise]
         :default :revise})

      (task correct
        {:title
          "Writer agent resolves the editorial conformance findings
          within the granted edit authority"
         :executor {:kind :agent :role "writer"}
         :instructions
          "Read the failed conformance finding alongside the pinned
          passage, baseline and grant. Record how each issue will be
          handled. Apply a correction only within that grant, preserving
          protected language unless the author explicitly directs the
          particular change. Seek an author decision on ambiguous
          substitutions or unapproved changes and record any open items.
          Recheck the affected passages, citations and Markdown.
          Preserve the rejected revision, identify the replacement parts
          and hand them back for a new run starting at preflight. This
          occurrence ends the current path at incomplete."
         :inputs
          {:revision
            {:type :string :required true
             :description "The rejected draft reference."}
           :brief
            {:type :string :required true
             :description
              "Source baseline, protected wording and authorized
              editing scope."}
           :conformance_report
            {:type :string :required true
             :description
              "Cited deviations and corrections requested by the
              conformance reviewer."}}
         :outputs
          {:replacement_revision
            {:type :string :required true
             :description
              "Immutable reference to the corrected ordered Markdown
              for a fresh run."}
           :disposition
            {:type :string :required true
             :description
              "Finding-by-finding changes, explicit author
              directions and outstanding issues."}}})

      (end incomplete {:result :exception})

      (task review
        {:title
          "Reviewer agent compiles REVIEW findings on readability, fact
          checking, provenance and copy editing"
         :executor {:kind :agent :role "reviewer"}
         :instructions
          "Recheck guidance for REVIEW. Read all parts, including
          transitions, and run a report-only grammar pass with the
          project and author dictionary, ignores and dialect. Have the
          fact-checker test names, dates, quantities, causal claims and
          quotations against the cited sources and record contradictions
          or missing support. Independently have the provenance reviewer
          trace significant assertions to their original evidence,
          identify private or inaccessible material and say what the
          intended reader can verify. Ask the readability critic to
          locate loss of clarity and the copy-editor to quote mechanical
          or consistency issues with proposed fixes. Reconcile
          duplicates by passage, retain disagreements with attribution,
          and report unavailable checks, inaccessible sources and
          unresolved claims. Return proposals against the pinned
          revision."
         :inputs
          {:revision
            {:type :string :required true
             :description "Pinned Markdown and part order."}
           :brief
            {:type :string :required true
             :description
              "Editorial guidance, intended audience, source material
              and report paths."}
           :draft_report
            {:type :string :required true
             :description
              "Prior findings, source gaps and check limitations."}}
         :outputs
          {:review_report
            {:type :string :required true
             :description
              "Located readability, accuracy, provenance and
              copy-edit findings with evidence, disagreements and
              open questions."}}})

      (task red-team
        {:title
          "Independent reader agent challenges the argument and collects
          a separate cold read using only the essay and reader persona"
         :executor {:kind :agent :role "independent-reader"}
         :instructions
          "Dispatch two independent read-only assignments. Give the
          argument critic the complete essay in order and ask them to
          reconstruct the thesis, test each inference, identify
          plausible counterexamples, and explain which objections change
          the conclusion. Require a passage and consequence for each
          challenge. Give a fresh cold reader only the ordered essay
          text and the standalone target-reader persona. Withhold the
          rest of AUDIENCE, VOICE, research, citations as separate
          source material, editorial history, other agents' reports and
          author intent outside the text. If the persona is absent,
          obtain it before dispatch. Ask for one uninterrupted first
          read as that reader: where attention slipped, what confused
          them, where hedging weakened conviction, what the close led
          them to believe or do. Have them quote the triggering lines.
          Collect the two responses independently and preserve both
          perspectives even where they disagree."
         :inputs
          {:revision
            {:type :string :required true
             :description
              "Exact ordered essay text available to both readers."}
           :persona
            {:type :string :required true
             :description
              "Only the resolved reader persona, including any essay
              audience override."}}
         :outputs
          {:argument_report
            {:type :string :required true
             :description
              "Located challenges to the argument and their
              consequences."}
           :cold_read
            {:type :string :required true
             :description
              "First-time reactions in reading order, conviction
              assessment and takeaway."}}})

      (task premise-pair
        {:title
          "Argument editor agent checks the premise fingerprints and
          reuses or collects the curmudgeon and steelman responses"
         :executor {:kind :agent :role "argument-editor"}
         :instructions
          "Run the referenced premise helper on every ordered part and
          resolve the two designated sidecar paths from the primary
          part. Inspect both artifacts, their premise_fingerprint and
          their ordered source_part_fingerprints. Reuse the pair only
          when both are readable and complete, their identities, part
          order and all fingerprints match, and no fresh pass was
          requested. A missing, stale or malformed member invalidates
          the pair. Otherwise supply the status, ordered text,
          fingerprints and individual destination to a curmudgeon. Ask
          for a coherent counter-essay that attacks the strongest
          version of the premise with evidence, states its alternative
          and identifies what would change its conclusion. After
          checking that artifact, send it with the same source context
          to a separate steelman reviewer. For each contention, weigh
          both cases, name the surviving objection, and recommend a
          change, deletion, revision or targeted research with reasons.
          Each specialist writes only its designated sidecar, records
          the supplied provenance and leaves the essay untouched. Reopen
          both artifacts to verify their contents, fingerprints and the
          steelman's reference to the actual counter-essay. Report a
          failed check or missing artifact explicitly."
         :inputs
          {:revision
            {:type :string :required true
             :description "Pinned essay parts in reading order."}
           :brief
            {:type :string :required true
             :description
              "Primary part, review status and resolved artifact
              destinations."}
           :fresh_pair
            {:type :string :required false
             :description
              "Explicit request to repeat both readings even if saved
              fingerprints match."}}
         :outputs
          {:pair_report
            {:type :string :required true
             :description
              "Reuse or regeneration decision, checked sidecar
              references, ordered fingerprints, conclusions and any
              failure."}}})

      (task ready
        {:title
          "Editor agent completes READY source checks, opted-in visual
          checks and final editorial review"
         :executor {:kind :agent :role "editor"}
         :instructions
          "Recheck guidance for READY. Scan every pinned part for
          [needs-source]. For each gap obtain supporting evidence, an
          authorized qualification or deletion, or a specific recorded
          author override. For each active visual anchor, match the
          illustration record and verify a selected asset or explicit
          no-image choice. When an asset is selected, inspect its
          relative link, legibility, caption or alt text, and its fit
          with the claim. Only opted-in visuals need selections. Collect
          fresh voice and readability checks for register, protected
          phrasing and argument flow. Have the fact and provenance
          reviewers verify claims and origins, and the footnoter open
          citations, check their support and identify missing sources.
          Repeat the argument challenge and an isolated first reading
          with only essay and persona. Verify both premise sidecars
          using the ordered-part checks and regenerate the pair in
          sequence if invalidated. Run grammar and copy-edit checks on
          the resulting text, including captions, notes and Markdown
          links. Keep writes serial and within the grant. If any edit
          would change the pinned draft, send it for revision and a
          fresh run. Summarize checked artifacts, source overrides,
          unresolved findings, skipped checks and limitations for the
          author. Hold conversion until that person approves this exact
          revision."
         :inputs
          {:revision
            {:type :string :required true
             :description
              "Immutable Markdown candidate for the author decision."}
           :brief
            {:type :string :required true
             :description
              "Guidance, persona, permissions, format, visual plans and
              artifact paths."}
           :review_report
            {:type :string :required true
             :description "REVIEW findings and evidence."}
           :argument_report
            {:type :string :required true
             :description "Argument challenges on this revision."}
           :cold_read
            {:type :string :required true
             :description "Isolated first-reader findings."}
           :pair_report
            {:type :string :required true
             :description
              "Premise fingerprints, validation results and sidecar
              references."}
           :overrides
            {:type :string :required false
             :description
              "Author-issued source exceptions tied to exact passages
              and revision."}}
         :outputs
          {:ready_report
            {:type :string :required true
             :description
              "Located editorial findings, source and visual check
              results, premise-pair status, overrides, limitations
              and readiness recommendation."}}})

      (task decision
        {:title
          "Human author decides whether the essay is ready for the
          requested format and records remaining finding dispositions"
         :executor {:kind :human :role "author"}
         :instructions
          "Human author: inspect the identified revision in reading
          order, the READY evidence, conflicting readings and all
          remaining findings. For each outstanding issue, record whether
          to keep the passage, require a specific edit or seek more
          evidence. Identify any source override by claim and state
          exactly what change to protected language, if any, you
          authorize. Choose approve only for the reviewed revision and
          requested format when the checks and dispositions support
          release. Choose revise when further work or a changed
          candidate needs review. The orchestrator must wait for your
          explicit response, record its reference and forward your
          stated route to decision-gate. Silence, a specialist
          recommendation and a passing check supply no approval."
         :inputs
          {:revision
            {:type :string :required true
             :description "Exact ordered text proposed for approval."}
           :brief
            {:type :string :required true
             :description
              "Requested format, protections and current permissions."}
           :ready_report
            {:type :string :required true
             :description
              "READY evidence and references to the readings,
              exceptions and outstanding issues."}}
         :outputs
          {:route
            {:type :string :required true
             :description
              "Explicit author choice of approve or revise."}
           :decision_record
            {:type :string :required true
             :description
              "String reference to the recorded human decision,
              revision, dispositions, scope and any overrides."}}})

      (exclusive-gateway decision-gate
        {:title "Is this revision approved?"
         :outcomes [:approve :revise]
         :default :revise})

      (task rework
        {:title
          "Writer agent records the author dispositions, makes
          authorized edits and identifies the revised Markdown parts"
         :executor {:kind :agent :role "writer"}
         :instructions
          "Read the human record against the exact revision. Map each
          disposition to its passage and use the author's wording and
          scope to determine which changes are authorized. Preserve
          accepted text and protected verdicts, analogies and hedges
          unless the author directs a specific change. Apply authorized
          edits serially in Markdown, verify affected citations, assets
          and part order, and identify issues still awaiting direction.
          Retain the earlier revision and decision. Return the
          replacement reference and a record of what changed so the
          orchestrator can close at revision-required and begin the
          replacement's review at preflight."
         :inputs
          {:revision
            {:type :string :required true
             :description "Candidate reviewed by the human author."}
           :decision_record
            {:type :string :required true
             :description
              "Recorded human revision request, dispositions and
              specific grants."}
           :brief
            {:type :string :required true
             :description
              "Original scope, source order, protections and artifact
              locations."}
           :ready_report
            {:type :string :required true
             :description
              "Findings and evidence to which the author responded."}}
         :outputs
          {:replacement_revision
            {:type :string :required true
             :description
              "Immutable reference to the revised ordered Markdown."}
           :disposition
            {:type :string :required true
             :description
              "Record linking each author direction to a changed
              passage, retained text or pending issue."}}})

      (end approved
        {:outputs
          {:revision {:type :string :from :draft}
           :decision_record {:type :string :from :decision}}})

      (end revision-required {:result :exception})

      (ref preflight
        "https://github.com/dixson3/blog-voice/blob/a023f896716f2abe6813167b0bfce3dc5164dda1/skills/pv-preflight/scripts/preflight.py"
        {:role "helper-script"})

      (ref premise-pair "file:premise_fingerprint.py"
        {:role "helper-script"})
      (sequence-flow start-preflight begin preflight)
      (sequence-flow prepare-draft preflight draft)
      (sequence-flow check-draft draft conformance)
      (sequence-flow route-check conformance conformance-gate)
      (sequence-flow open-review conformance-gate review
        {:outcome :pass})
      (sequence-flow correct-gaps conformance-gate correct
        {:outcome :revise})
      (sequence-flow repeat-check correct incomplete)
      (sequence-flow challenge-revision review red-team)
      (sequence-flow check-premise red-team premise-pair)
      (sequence-flow final-edit premise-pair ready)
      (sequence-flow collect-findings ready decision)
      (sequence-flow route-decision decision decision-gate)
      (sequence-flow accept-revision decision-gate approved
        {:outcome :approve})
      (sequence-flow address-findings decision-gate rework
        {:outcome :revise})
      (sequence-flow request-review rework revision-required))))
```
