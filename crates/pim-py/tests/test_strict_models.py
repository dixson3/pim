"""plan-013 C4 (#21): the generated Edge / ExternalRef models are closed like
the Rust shapes they mirror. Unknown top-level fields are refused; free-form
nested props, custom ref kinds and omitted defaults stay valid."""

from __future__ import annotations

import pytest
from pim import Edge, ExternalRef
from pydantic import ValidationError

H1 = "1" * 64
H2 = "2" * 64


def test_edge_valid_shapes_and_free_props() -> None:
    e = Edge.model_validate({"id": H1, "from": H1, "to": H2, "type": "blocks"})
    assert e.props is None
    e = Edge.model_validate(
        {"id": H1, "from": H1, "to": H2, "type": "b", "props": {"x_future": {"deep": [1, {"k": None}]}}}
    )
    assert e.props == {"x_future": {"deep": [1, {"k": None}]}}


def test_edge_unknown_field_is_refused() -> None:
    with pytest.raises(ValidationError):
        Edge.model_validate({"id": H1, "from": H1, "to": H2, "type": "b", "weight_v2": 3})


def test_external_ref_valid_shapes_custom_kind_and_default_role() -> None:
    r = ExternalRef.model_validate({"id": H1, "kind": "url", "target": "https://x"})
    assert r.role is None
    r = ExternalRef.model_validate({"id": H1, "kind": {"custom": "jira"}, "target": "X-1", "role": "source"})
    assert r.role == "source"


def test_external_ref_unknown_field_is_refused() -> None:
    with pytest.raises(ValidationError):
        ExternalRef.model_validate({"id": H1, "kind": "url", "target": "t", "checksum": "abc"})
