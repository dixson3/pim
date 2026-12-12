"""Read diagram inputs from the example definitions. James Dixson, MIT."""

import json
import re
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
REVIEW = ROOT / "examples/review-processes"
STRING = r'"(?:[^"\\]|\\.)*"'
TOKEN = re.compile(STRING + r'|;[^\n]*|[()\[\]{}]|[^\s,;()\[\]{}"]+')
PAIRS = {"(": ")", "[": "]", "{": "}"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def forms(path):
    """Read the lists, vectors, maps and scalar tokens used by these fixtures."""
    tokens = iter(t for t in TOKEN.findall(path.read_text(encoding="utf-8")) if not t.startswith(";"))

    def parse(lexeme):
        if lexeme not in PAIRS:
            require(lexeme not in PAIRS.values(), f"Unexpected {lexeme} in {path}")
            if lexeme.startswith('"'):
                try:
                    # EDN permits literal line breaks inside quoted prose.
                    return json.loads(lexeme, strict=False)
                except ValueError as error:
                    raise ValueError(f"Invalid quoted string in {path}") from error
            return lexeme
        values = []
        for child in tokens:
            if child == PAIRS[lexeme]:
                if lexeme == "{":
                    require(len(values) % 2 == 0, f"Unpaired map field in {path}")
                    return dict(zip(values[::2], values[1::2], strict=True))
                return values
            values.append(parse(child))
        raise ValueError(f"Unclosed {lexeme} in {path}")

    document, = (parse(t) for t in tokens)
    require(document[0] == "pim", f"Expected PIM document in {path}")
    namespaces = [n for n in document if isinstance(n, list) and n[0] == "namespace"]
    return [form for ns in namespaces for form in ns[3:] if isinstance(form, list)]


@dataclass
class Review:
    nodes: dict
    edges: list

    @classmethod
    def load(cls, name):
        path = REVIEW / f"{name}.edn"
        process, = [f for f in forms(path) if f[0] == "process"]
        nodes = {}
        edges = []
        for kind, key, *values in process[3:]:
            if kind == "sequence-flow":
                source, target, *properties = values
                outcome = properties[0][":outcome"][1:] if properties else None
                edges.append((source, target, outcome))
            elif kind == "ref":
                # References annotate elements and do not add activity nodes or routes.
                continue
            else:
                require(kind in {"start", "task", "end", "exclusive-gateway"} and key not in nodes,
                        f"Unexpected {kind} {key} in {path}")
                nodes[key] = (kind, values[0] if values else {})
        return cls(nodes, edges)

    def layout(self):
        """Put the approval path on the left and each terminating correction on the right."""
        x, right = 108, 312
        y, pitch = 117, 88
        positions = {}
        key = "begin"
        while key:
            require(key not in positions, f"Cycle at {key}")
            positions[key] = (x, y)
            out = [(b, o) for a, b, o in self.edges if a == key]
            kind, props = self.nodes[key]
            if kind == "exclusive-gateway":
                guards = {guard for _, guard in out}
                require(len(out) == 2 and guards == {v[1:] for v in props[":outcomes"]}
                        and props[":default"] == ":revise" and "revise" in guards,
                        f"Invalid guarded routes at {key}")
                correction, = [b for b, o in out if o == "revise"]
                final, = [b for a, b, o in self.edges if a == correction and o is None]
                require(self.nodes[correction][0] == "task" and self.nodes[final][0] == "end"
                        and self.nodes[final][1].get(":result") == ":exception",
                        f"Expected terminating correction at {key}")
                positions[correction] = (right, y + pitch)
                positions[final] = (right, y + pitch * 2)
                key, = [b for b, o in out if o in {"pass", "approve"}]
            elif kind == "end":
                require(not out and key == "approved", "Unexpected approval end")
                key = None
            else:
                require(len(out) == 1 and out[0][1] is None, f"Unexpected control flow at {key}")
                key = out[0][0]
            y += pitch
        require(positions.keys() == self.nodes.keys(), "Unplaced review nodes")
        return positions
