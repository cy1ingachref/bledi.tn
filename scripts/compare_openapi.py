#!/usr/bin/env python3
"""Diff the Rust-generated OpenAPI surface against FastAPI's `openapi.json`.

The gate compares, for every path and HTTP method:

* path and method presence;
* parameter name, location, requiredness, type and declared constraints
  (`minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `minLength`,
  `maxLength`, `default`, `enum`);
* declared response status codes.

`anyOf: [T, null]` (FastAPI's `Optional[T]`) is normalised to `T`. Descriptions,
titles, tags and response body schemas are intentionally ignored: many Python
endpoints are untyped, while their actual JSON bodies are covered by the parity
corpus in `tests/parity/`. This keeps the gate about the HTTP surface that
clients and the Rust validation layer must agree on.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

METHODS = ("get", "post", "put", "delete", "patch")
CONSTRAINT_KEYS = (
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "minLength",
    "maxLength",
    "default",
    "enum",
)


def normalize_schema(schema: Any) -> dict[str, Any]:
    """Reduce a Pydantic/utoipa schema to the comparable contract bits."""
    if not isinstance(schema, dict):
        return {"type": None}
    if "anyOf" in schema:
        branches = [s for s in schema["anyOf"] if s.get("type") != "null"]
        schema = {**schema, **branches[0]} if branches else {}
    out: dict[str, Any] = {"type": schema.get("type")}
    for key in CONSTRAINT_KEYS:
        if key in schema:
            out[key] = schema[key]
    return out


def normalize_operation(op: dict[str, Any]) -> dict[str, Any]:
    params = []
    for param in op.get("parameters", []):
        params.append(
            {
                "name": param["name"],
                "in": param["in"],
                "required": bool(param.get("required", False)),
                "schema": normalize_schema(param.get("schema", {})),
            }
        )
    return {
        "parameters": params,
        "responses": sorted(str(code) for code in op.get("responses", {})),
    }


def normalize_document(doc: dict[str, Any]) -> dict[str, Any]:
    return {
        path: {
            method: normalize_operation(op)
            for method, op in item.items()
            if method in METHODS
        }
        for path, item in doc.get("paths", {}).items()
    }


def diff_surfaces(python: dict[str, Any], rust: dict[str, Any]) -> list[str]:
    """Return human-readable contract differences, empty when identical."""
    diffs: list[str] = []
    for path in sorted(set(python) - set(rust)):
        diffs.append(f"path {path}: missing from Rust OpenAPI")
    for path in sorted(set(rust) - set(python)):
        diffs.append(f"path {path}: extra in Rust OpenAPI")
    for path in sorted(set(python) & set(rust)):
        py_ops, rs_ops = python[path], rust[path]
        for method in sorted(set(py_ops) - set(rs_ops)):
            diffs.append(f"{method.upper()} {path}: missing from Rust OpenAPI")
        for method in sorted(set(rs_ops) - set(py_ops)):
            diffs.append(f"{method.upper()} {path}: extra in Rust OpenAPI")
        for method in sorted(set(py_ops) & set(rs_ops)):
            if py_ops[method] != rs_ops[method]:
                diffs.append(
                    f"{method.upper()} {path} differs:"
                    f"\n  python: {json.dumps(py_ops[method], sort_keys=True)}"
                    f"\n  rust:   {json.dumps(rs_ops[method], sort_keys=True)}"
                )
    return diffs


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--python", type=Path, required=True,
                    help="FastAPI openapi.json")
    ap.add_argument("--rust", type=Path, required=True,
                    help="JSON printed by the export_openapi example")
    ap.add_argument("--out", type=Path, default=None,
                    help="optional path for the normalized diff report")
    args = ap.parse_args(argv)

    python_doc = json.loads(args.python.read_text(encoding="utf-8"))
    rust_doc = json.loads(args.rust.read_text(encoding="utf-8"))
    python = normalize_document(python_doc)
    rust = normalize_document(rust_doc)
    diffs = diff_surfaces(python, rust)

    report = {
        "paths": {"python": len(python), "rust": len(rust)},
        "operations": {
            "python": sum(len(ops) for ops in python.values()),
            "rust": sum(len(ops) for ops in rust.values()),
        },
        "differences": diffs,
    }
    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
    print(text)
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
