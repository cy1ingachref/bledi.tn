"""Road graph setup errors must not masquerade as usable geometry."""
from unittest.mock import patch

import pytest

from bledi_transit.adapters.graphs.road_graph import load_graph


def test_pointer_fails_before_numpy_load(tmp_path):
    graph = tmp_path / "road_graph.npz"
    graph.write_text(
        "version https://git-lfs.github.com/spec/v1\n"
        f"oid sha256:{'0' * 64}\nsize 123\n",
        encoding="ascii",
    )
    with patch("bledi_transit.adapters.graphs.road_graph.np.load") as loader:
        with pytest.raises(RuntimeError, match="Git LFS pointer"):
            load_graph(str(graph))
        loader.assert_not_called()


def test_absent_graph_still_allows_degraded_mode(tmp_path):
    assert load_graph(str(tmp_path / "absent.npz")) is None


def test_corrupt_graph_is_not_silently_degraded(tmp_path):
    graph = tmp_path / "broken.npz"
    graph.write_bytes(b"not a graph")
    with pytest.raises(Exception):
        load_graph(str(graph))
