"""Draw the calculator issue graph and check its named invocations. James Dixson, MIT."""

import ast

from draw import AMBER, BLUE, GREEN, MUTED, WHITE, Drawing, box, card, label, mark
from fixtures import ROOT, forms, require

HERE = ROOT / "examples/calculator"
TICKETS = {
    "acceptance": (108, 206, "Specify test cases", "Test author agent"),
    "arithmetic": (108, 355, "Implement arithmetic", "Arithmetic agent"),
    "form": (312, 476, "Build calculator form", "UI author agent"),
    "wire": (108, 609, "Connect form to code", "UI author agent"),
    "release": (108, 758, "Hand off calculator", "Release agent"),
}
ROUTES = {
    ("arithmetic", "acceptance"): [(108, 329), (108, 234)],
    ("wire", "arithmetic"): [(108, 583), (108, 383)],
    ("wire", "form"): [(154, 583), (154, 476), (213, 476)],
    ("release", "wire"): [(108, 732), (108, 637)],
}


def calls(node, method):
    return [c for c in ast.walk(node) if isinstance(c, ast.Call)
            and isinstance(c.func, ast.Attribute) and c.func.attr == method]


def literal(node):
    return ast.literal_eval(node)


def check_driver(owners):
    """Check the driver’s mounts, sealed hook names and calls in its owner loop."""
    driver = ast.parse((HERE / "plan_demo.py").read_text())
    scenario, = [n for n in driver.body if isinstance(n, ast.ClassDef) and n.name == "Scenario"]
    methods = {n.name: n for n in scenario.body if isinstance(n, ast.FunctionDef)}
    declared, = [n for n in driver.body if isinstance(n, ast.Assign)
                 and any(isinstance(t, ast.Name) and t.id == "HOOKS" for t in n.targets)]
    hooks = literal(declared.value)
    mounted = {}
    for call in calls(methods["setup"], "pim"):
        if len(call.args) >= 6 and [s.value for s in call.args[:3] if isinstance(s, ast.Constant)] == ["reviews", "graph", "mount"]:
            file_expr = call.args[3]
            if not isinstance(file_expr, ast.BinOp):
                raise ValueError("Expected process fixture mount path")
            path = (HERE.parent if ast.unparse(file_expr.left) == "HERE.parent" else HERE) / literal(file_expr.right)
            mounted[literal(call.args[5])] = {f[1] for f in forms(path) if f[0] == "process"}
    for target in hooks.values():
        alias, process = target.split("#")
        require(process in mounted[alias], f"Missing process for {target}")
    setup_loop, = [n for n in ast.walk(methods["setup"]) if isinstance(n, ast.For) and calls(n, "pim")]
    require(set(literal(setup_loop.iter)) == owners, "Guard owners differ from the issue plan")
    seal, = calls(setup_loop, "pim")
    require([literal(a) for a in seal.args[:4]] == ["work", "node", "guard", "seal"]
            and ast.unparse(seal.args[4]) == "self.ids[owner]", "Unexpected guard target")
    bindings = [literal(a) for a in seal.args[5:]]
    require(bindings[::2] == ["--hook"] * len(hooks) and set(bindings[1::2]) == hooks.keys(),
            "Sealed hook names differ from invoked processes")
    loop, = [n for n in ast.walk(methods["exercise"]) if isinstance(n, ast.For) and calls(n, "suite")]
    require({a for a, _ in literal(loop.iter)} == owners, "Invocation owners differ from the issue plan")
    invoked = set()
    for method in ("suite", "review"):
        caller, = calls(loop, method)
        call, = calls(methods[method], "invoke")
        require(ast.unparse(caller.args[0]) == ast.unparse(call.args[0]) == "owner", "Hook owner changed")
        invoked.add(literal(call.args[1]))
    require(invoked == hooks.keys(), "Invocations differ from named hooks")
    args, = [a.value for a in methods["invoke"].body if isinstance(a, ast.Assign) and isinstance(a.value, ast.Tuple)]
    values = [ast.unparse(v) for v in args.elts]
    require(values[:9] == ["'run'", "'invoke'", "HOOKS[hook]", "'--owner'", "self.ids[owner]",
                           "'--owner-namespace'", "'work'", "'--hook'", "hook"], "Unexpected invocation binding")
    return hooks


def model():
    definition = forms(HERE / "calculator-plan.edn")
    epic, = [f for f in definition if f[0] == "epic"]
    tasks = {f[1]: f[2] for f in definition if f[0] == "task"}
    children = [f[3] for f in definition if f[0] == "contains" and f[2] == epic[1]]
    require(epic[1] == "ship" and set(children) == tasks.keys() == TICKETS.keys(), "Calculator epic membership changed")
    edges = [(f[2], f[3]) for f in definition if f[0] == "depends-on"]
    require(set(edges) == ROUTES.keys() and len(edges) == len(ROUTES), "Calculator prerequisites changed")
    owners = {key for key, props in tasks.items() if props.get(":completion_guard") == "true"}
    return epic, tasks, children, edges, owners, check_driver(owners)


def draw(record, data):
    epic, tasks, children, edges, owners, hooks = data
    d = Drawing(record, 869, ["Solid arrows point to prerequisites.", "Dashed arrows invoke named review processes."])
    group = mark(d.root, "g", data_node="ship", data_children=" ".join(children))
    box(group, 12, 103, 396, 61, WHITE)
    label(group, 26, 129, epic[2][":title"], 19, 660, "start")
    label(group, 26, 151, "Epic ship contains all five blue tasks.", 16, anchor="start", color=MUTED)
    for a, b in edges:
        d.arrow(ROUTES[a, b], a, b, data_relation="depends-on")
    for owner in sorted(owners):
        _, y, _, _ = TICKETS[owner]
        for hook, dy in [("test-suite", -42), ("code-review", 42)]:
            run = f"{owner}/{hook}"
            hy = y + dy
            port = y + (9 if dy > 0 else -9)
            d.arrow([(205, port), (222, port), (222, hy), (241, hy)], owner, run,
                    stroke_dasharray="5 3", data_relation="invoke", data_hook=hook)
            node = mark(d.root, "g", data_node=run, data_process=hooks[hook], data_owner=owner)
            box(node, 243, hy - 25, 165, 50, GREEN if hook == "test-suite" else AMBER, radius=15)
            label(node, 325, hy - 5, hook, 18, 660)
            label(node, 325, hy + 18, "Test run" if hook == "test-suite" else "Review run", 16, color=MUTED)
    for key, (x, y, title, who) in TICKETS.items():
        node = mark(d.root, "g", data_node=key)
        mark(node, "title").text = tasks[key][":title"]
        card(node, x, y, title, who, BLUE)
    label(d.root, 16, 818, "Each guarded task needs two successful runs.", 17, anchor="start")
    label(d.root, 16, 843, "Release records all four run IDs.", 17, anchor="start", color=MUTED)
    return d
