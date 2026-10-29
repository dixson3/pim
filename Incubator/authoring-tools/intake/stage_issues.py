#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Stage reviewed issue manifests in bd; never write GitHub or commit files.

MIT, Copyright (c) 2026 James Dixson.
Durable per-item receipts support resume; an unreceipted matching title fails
closed so an interruption after creation cannot silently create a duplicate.
"""
import argparse
import json
import subprocess
import tempfile
from pathlib import Path


def bd(*args):
    result = subprocess.run(["bd", *args], check=True, capture_output=True, text=True)
    text = result.stdout
    decoder = json.JSONDecoder()
    for index, char in enumerate(text):
        if char not in "[{":
            continue
        try:
            value, _ = decoder.raw_decode(text[index:])
        except json.JSONDecodeError:
            continue
        if isinstance(value, dict) and "error" in value:
            raise RuntimeError(value["error"])
        return value
    raise RuntimeError("bd returned no JSON: " + text[:300])


def save(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(json.dumps(data, indent=2) + "\n")
    temporary.replace(path)


def load(path):
    try:
        return json.loads(path.read_text())
    except (OSError, json.JSONDecodeError) as error:
        raise ValueError(f"Cannot read manifest/receipt {path}: {error}") from error


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, action="append", required=True)
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument("--dependencies", action="store_true")
    args = parser.parse_args()
    items = [item for path in args.manifest for item in load(path)]
    keys = [item["key"] for item in items]
    if len(keys) != len(set(keys)):
        raise ValueError("Duplicate manifest keys")
    for item in items:
        if not item["title"].strip() or not item["body"].strip():
            raise ValueError("Empty title/body")
        if any(key not in keys for key in item.get("depends", [])):
            raise ValueError("Unknown dependency key")
    receipt = load(args.receipt) if args.receipt.exists() else {}
    existing_rows = bd("list", "--all", "--json")
    if not isinstance(existing_rows, list):
        raise ValueError("Unexpected bd list response")
    existing_titles = {row["title"] for row in existing_rows}
    for item in items:
        key = item["key"]
        if key in receipt:
            existing = bd("show", receipt[key]["id"], "--json")
            row = existing[0] if isinstance(existing, list) else existing
            if row["title"] != item["title"]:
                raise ValueError(f"Existing title changed: {key}")
            continue
        if item["title"] in existing_titles:
            raise ValueError(f"Unreceipted matching title: {key}; inspect bd before retrying")
        with tempfile.NamedTemporaryFile(mode="w", suffix=".md") as body:
            body.write(item["body"])
            body.flush()
            created = bd("create", item["title"], "--type", "task", "--priority",
                         str(item["priority"]), "--body-file", body.name, "--json")
        if not isinstance(created, dict) or not created.get("id"):
            raise ValueError("Unexpected bd create response; inspect before retrying")
        receipt[key] = {"id": created["id"], "title": item["title"], "kind": item["kind"]}
        save(args.receipt, receipt)
        print(f"{key}: {created['id']}")
    if args.dependencies:
        for item in items:
            for key in item.get("depends", []):
                subprocess.run(["bd", "dep", "add", receipt[item["key"]]["id"],
                                receipt[key]["id"], "--type", "blocks"], check=True,
                               stdout=subprocess.DEVNULL)
        subprocess.run(["bd", "dep", "cycles"], check=True)
    print(f"Staged {len(items)} coarse issues. No upstream writes performed.")


if __name__ == "__main__":
    main()
