# Feed the JSON envelope from `pim node show OCCURRENCE` to jq -ef this file.
# Each occurrence carries the task definition captured when the run started.
def target($type):
  [.edges_out[] | select(.type == $type) | .to] |
  if length == 1 then .[0] else error("expected one \($type) edge") end;

if .ok != true then error(.error.message // "node show failed") else .data.node end |
if .kind != "occurrence" or .props.definition.kind != "task" then
  error("expected an occurrence with a start-time task definition")
else
  {run: target("in-run"), occurrence: .id, status: .props.status,
   element: .props.element, element_id: target("occurrence-of"),
   definition: .props.definition.props}
end
