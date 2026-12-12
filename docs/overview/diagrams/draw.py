"""Draw offline PIM figures with the Python standard library. James Dixson, MIT."""

from pathlib import Path
from xml.etree import ElementTree as ET

from fixtures import REVIEW, forms

INK = "#203a40"
MUTED = "#405965"
LINE = "#506973"
PAPER = "#fbfaf6"
BLUE = "#e4eff3"
GREEN = "#dfefe6"
AMBER = "#f5eada"
WHITE = "#ffffff"
WIDTH = 420


def mark(parent, tag, **attrs):
    return ET.SubElement(parent, tag, {k.replace('_', '-'): str(v) for k, v in attrs.items()})


def label(parent, x, y, value, size=18, weight=500, anchor="middle", color=INK):
    mark(parent, "text", x=x, y=y, fill=color, font_size=size, font_weight=weight,
         text_anchor=anchor).text = value


def box(parent, x, y, w, h, fill, radius=6, stroke=LINE):
    return mark(parent, "rect", x=x, y=y, width=w, height=h, rx=radius, fill=fill,
                stroke=stroke, stroke_width=1.6)


class Drawing:
    def __init__(self, record, height, subtitle, open_tip=False):
        self.name = "pim-" + Path(record["file"]).stem
        self.root = ET.Element("svg", {
            "xmlns": "http://www.w3.org/2000/svg", "lang": "en", "role": "img",
            "viewBox": f"0 0 {WIDTH} {height}", "width": str(WIDTH), "height": str(height),
            "style": "display:block;width:100%;max-width:32rem;height:auto;margin-inline:auto",
            "aria-labelledby": self.name + "-title", "aria-describedby": self.name + "-desc",
            "font-family": "system-ui, sans-serif",
        })
        mark(self.root, "title", id=self.name + "-title").text = record["title"]
        mark(self.root, "desc", id=self.name + "-desc").text = " ".join(record["description"])
        defs = mark(self.root, "defs")
        tip = mark(defs, "marker", id=self.name + "-arrow", refX=8, refY=5,
                   viewBox="0 0 10 10", markerWidth=10, markerHeight=10,
                   markerUnits="userSpaceOnUse", orient="auto")
        mark(tip, "path", d="M 1 1 L 8 5 L 1 9" + ("" if open_tip else " Z"),
             fill="none" if open_tip else LINE, stroke=LINE, stroke_width=1.7)
        mark(self.root, "rect", width=WIDTH, height=height, fill=PAPER)
        label(self.root, 16, 33, record["title"], size=23, weight=680, anchor="start")
        for i, line in enumerate(subtitle):
            label(self.root, 16, 58 + 22 * i, line, size=17, anchor="start", color=MUTED)

    def arrow(self, points, source, target, outcome=None, **attrs):
        if outcome:
            attrs["data_outcome"] = outcome
        mark(self.root, "polyline", points=" ".join(f"{x},{y}" for x, y in points),
             fill="none", stroke=LINE, stroke_width=2, stroke_linejoin="round",
             marker_end=f"url(#{self.name}-arrow)", data_from=source, data_to=target, **attrs)

    def xml(self):
        ET.indent(self.root, space="  ")
        return ET.tostring(self.root, encoding="utf-8") + b"\n"


def landscape(record):
    d = Drawing(record, 625, ["How agents coordinate a review"])
    box(d.root, 12, 81, 396, 78, BLUE)
    label(d.root, 28, 109, "Orchestrator", 21, 680, "start")
    label(d.root, 28, 136, "Dispatch agents and tools for a revision", 17, anchor="start")
    label(d.root, 28, 188, "Connect through the CLI, Node or Python", 17, anchor="start")
    box(d.root, 12, 210, 396, 312, "#f1f4ef", radius=8)
    label(d.root, 28, 241, "PIM", 23, 700, "start")
    label(d.root, 79, 240, "Shared graph memory", 18, anchor="start")
    cards = [
        (24, 260, "Issue", "Plan work", "Tasks and claims"),
        (215, 260, "Process", "Run reviews", "Steps and attempts"),
        (24, 371, "Guidance", "Apply rules", "Scope and intent"),
        (215, 371, "Provenance", "Trace evidence", "Claims and sources"),
    ]
    for x, y, app, action, objects in cards:
        box(d.root, x, y, 181, 99, WHITE)
        label(d.root, x + 12, y + 23, app, 16, 600, "start", MUTED)
        label(d.root, x + 12, y + 51, action, 20, 660, "start")
        label(d.root, x + 12, y + 79, objects, 16, anchor="start")
    label(d.root, 28, 502, "Jobs, reviews and evidence share one store.", 17, anchor="start")
    box(d.root, 12, 550, 396, 62, GREEN)
    label(d.root, 28, 576, "Saved history", 20, 660, "start")
    label(d.root, 28, 599, "Which revision, which finding, which decision?", 16, anchor="start")
    return d


ACTIONS = {
    "plan-review": {"draft": "Identify plan revision", "review": "Review plan items", "conformance": "Check plan structure",
                    "correct": "Correct structure", "red-team": "Challenge the plan", "rework": "Address findings"},
    "code-review": {"draft": "Identify candidate diff", "conformance": "Run project checks", "correct": "Repair failed checks",
                    "review": "Trace changed code", "red-team": "Probe failure cases", "rework": "Amend the patch"},
    "prosevoice": {"preflight": "Resolve edit authority", "draft": "Check essay draft", "conformance": "Check editorial fit",
                   "correct": "Correct the draft", "review": "Review text and facts", "red-team": "Challenge argument",
                   "premise-pair": "Check premise pair", "ready": "Check final essay", "rework": "Revise essay parts"},
}
ROLES = {"planner": "Planner agent", "author": "Author agent", "editor": "Editor agent", "writer": "Writer agent",
         "reviewer": "Review agent", "conformance-reviewer": "Conformance agent", "argument-editor": "Argument editor agent",
         "independent-reader": "Independent agent"}
ENDS = {"approved": "Accepted", "incomplete": "Incomplete", "revision-required": "Revision required"}
GATES = {"conformance-gate": "Pass?", "decision-gate": "Approve?"}


def role(props):
    executor = props[":executor"]
    name = executor[":role"]
    return f"Human {name}" if executor[":kind"] == ":human" else ROLES[name]


def card(node, x, y, title, subtitle, fill=BLUE, radius=4, dashed=False):
    border = box(node, x - 97, y - 26, 194, 52, fill, radius)
    if dashed:
        border.set("stroke-dasharray", "5 3")
    label(node, x, y - 3, title, 17, 670)
    label(node, x, y + 18, subtitle, 16, color=MUTED)


def extent(kind, activity):
    if kind == "start":
        return 8 if activity else 15
    if kind == "end" and activity:
        return 13
    return 26


def review(record, model, name, activity):
    positions = model.layout()
    bottom = max(y for _, y in positions.values())
    heading = (["UML activity · follow the arrows from the dot.", "Both decisions default to [revise]."] if activity else
               ["reviews · process app", "Flow arrows follow the selected outcome."])
    d = Drawing(record, bottom + 59, heading, open_tip=activity)
    for a, b, guard in model.edges:
        x, y = positions[a]
        tx, ty = positions[b]
        start = extent(model.nodes[a][0], activity)
        end = ty - extent(model.nodes[b][0], activity) - 2
        if x == tx:
            points = [(x, y + start), (tx, end)]
            lx, ly, anchor = x + 12, y + start + 21, "start"
        else:
            points = [(x + 61, y), (tx, y), (tx, end)]
            lx, ly, anchor = (x + 61 + tx) // 2, y - 8, "middle"
        d.arrow(points, a, b, guard)
        if guard:
            label(d.root, lx, ly, f"[{guard}]" if activity else guard, 16, 600, anchor)
    for key, (kind, props) in model.nodes.items():
        x, y = positions[key]
        node = mark(d.root, "g", data_node=key, data_kind=kind)
        if kind == "task":
            executor = props[":executor"]
            node.set("data-executor", executor[":kind"][1:])
            node.set("data-role", executor[":role"])
            mark(node, "title").text = props[":title"]
            action = "Record decision" if key == "decision" else ACTIONS[name][key]
            card(node, x, y, action, role(props), AMBER if executor[":kind"] == ":human" else BLUE,
                 15 if activity else 4)
        elif kind == "exclusive-gateway":
            mark(node, "polygon", points=f"{x},{y-26} {x+61},{y} {x},{y+26} {x-61},{y}",
                 fill=AMBER, stroke=LINE, stroke_width=1.8)
            label(node, x, y + 5, GATES[key], 16, 650)
        elif activity:
            if kind == "end":
                mark(node, "circle", cx=x, cy=y, r=13, stroke=INK, stroke_width=2, fill=PAPER)
                label(node, x, y + 37, ENDS[key], 17, 650)
            mark(node, "circle", cx=x, cy=y, r=8, fill=INK)
        elif kind == "start":
            box(node, x - 54, y - 15, 108, 30, WHITE, radius=15)
            label(node, x, y + 5, "Start · begin", 16)
        else:
            card(node, x, y, ENDS[key], key, GREEN if key == "approved" else AMBER, 24)
    return d


def issue_edges():
    stored = forms(REVIEW / "plan-issues.edn")
    return [(f[2], f[3], None) for f in stored if f[0] == "depends-on"] + [
        ("correct", "conformance", None), ("rework", "decision", None)]


def issue(record, model):
    positions = model.layout()
    positions["accept"] = positions["approved"]
    d = Drawing(record, positions["accept"][1] + 95,
                ["work · issue app", "Each blocks arrow points to a prerequisite."])
    label(d.root, 16, 123, "Solid tasks form the approval example.", 17, anchor="start", color=MUTED)
    label(d.root, 16, 147, "Dashed tasks are possible correction work.", 17, anchor="start", color=MUTED)
    edges = issue_edges()
    choices = {"red-team": "on pass", "correct": "on revise", "accept": "on approve", "rework": "on revise"}
    for source, target, _ in edges:
        x, y = positions[source]
        tx, ty = positions[target]
        points = [(x, y - 26), (tx, ty + 28)] if tx == x else [(x, y - 26), (x, ty), (tx + 99, ty)]
        d.arrow(points, source, target)
        if source in choices:
            label(d.root, x + 8, (y + ty) // 2, choices[source], 16, 600, "start")
    titles = {"draft": "Draft calculator plan", "review": "Review proposal", "conformance": "Check requirements",
              "red-team": "Find a missing case", "decision": "Record decision", "accept": "Record acceptance",
              "correct": "Correct structure", "rework": "Address findings"}
    for key in dict.fromkeys(n for a, b, _ in edges for n in (a, b)):
        title = titles[key]
        who = "Orchestrator" if key == "accept" else role(model.nodes[key][1])
        follow_up = key in {"correct", "rework"}
        node = mark(d.root, "g", data_node=key)
        x, y = positions[key]
        card(node, x, y, title, who, AMBER if follow_up or key == "decision" else BLUE, dashed=follow_up)
    label(d.root, 16, positions["accept"][1] + 73, "A replacement revision gets a fresh review.", 17,
          anchor="start", color=MUTED)
    return d
