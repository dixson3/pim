"""Check or regenerate the eight offline SVGs and their receipt. James Dixson, MIT."""

import argparse
import hashlib
import json
import sys
from graphlib import TopologicalSorter
from pathlib import Path

sys.dont_write_bytecode = True
import calculator  # noqa: E402
import draw  # noqa: E402
from fixtures import ROOT, Review, forms, require  # noqa: E402

HERE = Path(__file__).resolve().parent
CONTENT = HERE.parent / "content.json"
WALKTHROUGH = ("review-landscape.svg", "plan-activity.svg", "issue-dag.svg", "process-dag.svg")
EXAMPLES = {f"examples/review-processes/{name}.svg": f"examples/review-processes/{name}.md"
            for name in draw.ACTIONS}
CALCULATOR = "examples/calculator/calculator-plan.svg"
EXAMPLES[CALCULATOR] = "examples/calculator/README.md"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check_svg(svg, record, seen_ids):
    require(svg.tag == "svg" and svg.get("xmlns") == "http://www.w3.org/2000/svg"
            and svg.get("role") == "img" and svg.get("viewBox"), "Missing accessible SVG root")
    allowed = {"svg", "title", "desc", "defs", "marker", "path", "g", "rect", "circle",
               "polygon", "polyline", "text"}
    for el in svg.iter():
        require(el.tag in allowed, f"Unexpected SVG element {el.tag}")
        for key, value in el.attrib.items():
            if key == "xmlns" and el is svg:
                continue
            require(not (key.startswith("on") or key.endswith("href") or "://" in value),
                    f"Unexpected SVG attribute {key}")
    ids = [el.attrib["id"] for el in svg.iter() if "id" in el.attrib]
    require(len(ids) == len(set(ids)) and seen_ids.isdisjoint(ids), "Duplicate ID in inline figures")
    seen_ids.update(ids)
    title, desc = svg.find("title"), svg.find("desc")
    if title is None or desc is None:
        raise ValueError("Missing accessible name or description")
    require(title.text == record["title"] and desc.text == " ".join(record["description"]) and record["summary"],
            "Caption or text equivalent changed")
    require(svg.get("aria-labelledby") == title.get("id") and svg.get("aria-describedby") == desc.get("id"),
            "Broken accessible name or description")
    for tip in svg.findall(".//*[@marker-end]"):
        require(tip.get("marker-end") in {f"url(#{m.get('id')})" for m in svg.iter("marker")},
                "Unresolved local SVG marker")


def check_graph(svg, nodes, edges):
    actual_nodes = [el.attrib["data-node"] for el in svg.findall(".//*[@data-node]")]
    actual_edges = [(el.attrib["data-from"], el.attrib["data-to"], el.get("data-outcome"))
                    for el in svg.findall(".//*[@data-from]")]
    require(len(actual_nodes) == len(set(actual_nodes)) and set(actual_nodes) == set(nodes),
            "Duplicate, disconnected or missing SVG node")
    require(len(actual_edges) == len(set(actual_edges)) and set(actual_edges) == set(edges),
            "SVG edges differ from source")
    graph = TopologicalSorter()
    for a, b, _ in actual_edges:
        require(a in nodes and b in nodes, "SVG edge lacks endpoint")
        graph.add(b, a)
    tuple(graph.static_order())


def check_review(svg, model, activity):
    check_graph(svg, model.nodes, model.edges)
    texts = {e.text for e in svg.iter("text")}
    tip = svg.find(".//marker/path")
    require(tip is not None and (tip.get("fill") == "none") == activity, "Incorrect control-flow arrowhead")
    for node in svg.findall(".//*[@data-node]"):
        key = node.attrib["data-node"]
        kind, props = model.nodes[key]
        require(node.get("data-kind") == kind, f"Incorrect element kind at {key}")
        if kind == "task":
            executor = props[":executor"]
            require(node.get("data-executor") == executor[":kind"][1:] and node.get("data-role") == executor[":role"],
                    f"Incorrect executor at {key}")
            require((executor[":kind"] == ":human") == (key == "decision"), "Review the human decision boundary")
            rect = node.find("rect")
            require(rect is not None and (not activity or int(rect.attrib["rx"]) >= 12), "Missing action shape")
        elif kind == "exclusive-gateway":
            require(node.find("polygon") is not None, "Missing decision diamond")
            for guard in props[":outcomes"]:
                value = guard[1:]
                require((f"[{value}]" if activity else value) in texts, "Missing visible guard")
        elif activity:
            circles = node.findall("circle")
            require(len(circles) == (1 if kind == "start" else 2) and circles[-1].get("fill") == draw.INK,
                    "Incorrect UML initial or activity-final symbol")
    require(all(not any(a == k for a, _, _ in model.edges) for k, (kind, _) in model.nodes.items() if kind == "end"),
            "End with outgoing flow")


def check_issue(svg):
    source = forms(ROOT / "examples/review-processes/plan-issues.edn")
    tickets = {f[1] for f in source if f[0] == "task"}
    expected = [(f[2], f[3], None) for f in source if f[0] == "depends-on"]
    expected += [("correct", "conformance", None), ("rework", "decision", None)]
    require(len(tickets) == 6, "Update caption to match approval ticket count")
    check_graph(svg, tickets | {"correct", "rework"}, expected)
    for node in svg.findall(".//*[@data-node]"):
        outline = node.find("rect")
        require(outline is not None and (outline.get("stroke-dasharray") is None) == (node.get("data-node") in tickets),
                "Possible corrective work must be dashed")


def check_calculator(svg, data):
    epic, tasks, children, edges, owners, hooks = data
    invocations = {(o, f"{o}/{h}", None) for o in owners for h in hooks}
    check_graph(svg, {epic[1], *tasks, *(b for _, b, _ in invocations)},
                {(a, b, None) for a, b in edges} | invocations)
    group = svg.find(f".//*[@data-node='{epic[1]}']")
    require(group is not None and set(group.attrib['data-children'].split()) == set(children), "Wrong epic membership")
    for el in svg.findall(".//*[@data-from]"):
        owner, target = el.attrib["data-from"], el.attrib["data-to"]
        if (owner, target, None) in invocations:
            hook = el.attrib["data-hook"]
            run = svg.find(f".//*[@data-node='{target}']")
            require(el.get("data-relation") == "invoke" and el.get("stroke-dasharray") and run is not None
                    and run.get("data-process") == hooks[hook] and run.get("data-owner") == owner,
                    "Wrong owner-to-run binding")
        else:
            require(el.get("data-relation") == "depends-on" and not el.get("stroke-dasharray"), "Wrong prerequisite edge")


def render(record, reviews):
    name = record["file"]
    if name == WALKTHROUGH[0]:
        return draw.landscape(record)
    if name == WALKTHROUGH[2]:
        drawing = draw.issue(record, reviews["plan-review"])
        check_issue(drawing.root)
    elif name == CALCULATOR:
        data = calculator.model()
        drawing = calculator.draw(record, data)
        check_calculator(drawing.root, data)
    else:
        review = "plan-review" if name in WALKTHROUGH else Path(name).stem
        activity = name != "process-dag.svg"
        drawing = draw.review(record, reviews[review], review, activity)
        check_review(drawing.root, reviews[review], activity)
    return drawing


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", action="store_true", help="write the verified SVGs and receipt")
    args = parser.parse_args()
    content = CONTENT.read_bytes()
    try:
        inventory = json.loads(content)
        walkthrough, examples = inventory["diagrams"], inventory["example_diagrams"]
    except (KeyError, ValueError) as error:
        raise SystemExit(f"Cannot read {CONTENT}: {error}") from error
    require(tuple(d["file"] for d in walkthrough) == WALKTHROUGH, "Unexpected walkthrough inventory or order")
    require([(d["file"], d["page"]) for d in examples] == list(EXAMPLES.items()), "Unexpected example inventory or page")
    for page in EXAMPLES.values():
        require((ROOT / page).is_file(), f"Missing example narrative {page}")
    reviews = {name: Review.load(name) for name in draw.ACTIONS}
    outputs, hashes, fixtures, seen = {}, {}, {}, set()
    for record in walkthrough + examples:
        for key in ("sources", "fixtures"):
            for name in record[key]:
                path = (ROOT / name).resolve()
                require(path.is_relative_to(ROOT) and path.is_file(), f"Missing repository path {name}")
                if key == "fixtures":
                    fixtures[name] = digest(path.read_bytes())
                else:
                    require(name.startswith(("apps/", "docs/adr/")), f"Unpinned diagram source {name}")
        name = record["file"]
        drawing = render(record, reviews)
        check_svg(drawing.root, record, seen)
        path = (ROOT if name in EXAMPLES else HERE) / name
        outputs[path] = drawing.xml()
        hashes[name] = digest(outputs[path])
    receipt = {"version": 2, "content_sha256": digest(content), "sha256": hashes, "fixture_sha256": dict(sorted(fixtures.items()))}
    outputs[HERE / "receipt.json"] = (json.dumps(receipt, indent=2) + "\n").encode()
    files = {p.name for p in outputs if p.parent == HERE} | {"README.md", "calculator.py", "draw.py", "fixtures.py", "verify.py"}
    unexpected = sorted(p.name for p in HERE.iterdir() if p.is_file() and p.name not in files and not p.name.startswith("."))
    require(not unexpected, f"Unexpected diagram assets {unexpected}")
    for path, data in outputs.items():
        if args.build:
            path.write_bytes(data)
        else:
            require(path.is_file() and path.read_bytes() == data, f"Stale {path.name}. Run verify.py --build")
    print("Verified 4 walkthrough SVGs, 3 UML review activities, the calculator issue graph, "
          "4 named hook invocations, source fixtures and the diagram receipt.")


if __name__ == "__main__":
    main()
