#!/usr/bin/env python3
"""Export the current FastAPI OpenAPI document as JSON.

Used by `.github/workflows/contract.yml` to compare the Python API surface with
the Rust-generated document from `bledi-transit-http`.
"""
from __future__ import annotations

import json
import sys

from bledi_transit.main import create_app


def main() -> int:
    json.dump(create_app().openapi(), sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
