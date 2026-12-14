"""Plot the recorded BenchWiz samples. Run with matplotlib installed."""

import io
import json
from pathlib import Path

import matplotlib.pyplot as plt


HERE = Path(__file__).parent
COLORS = ("#126054", "#2451a6")


def plot(ax, receipt, title, labels):
    results = json.loads((HERE / receipt).read_text(encoding="utf-8"))
    for row, (entry, color) in enumerate(zip(results["benchmarks"], COLORS, strict=True)):
        milliseconds = [sample / 1e6 for sample in entry["samples_ns"]]
        median = entry["statistics"]["median_ns"] / 1e6
        ax.scatter(milliseconds, [row] * len(milliseconds), color=color, alpha=0.28, s=22)
        ax.scatter(median, row, marker="D", s=58, color=color, edgecolor="#ffffff", zorder=3)
        ax.annotate(
            f"{median:.3f} ms",
            (median, row),
            xytext=(0, 13),
            textcoords="offset points",
            ha="center",
            color=color,
            fontweight="bold",
        )
    ax.set(title=title, xlabel="Elapsed time (ms)", yticks=[0, 1], yticklabels=labels, ylim=(1.5, -0.5))
    ax.set_axisbelow(True)
    ax.grid(axis="x", alpha=0.18)
    ax.spines[["top", "right", "left"]].set_visible(False)
    ax.tick_params(axis="y", length=0)


with plt.rc_context({"svg.hashsalt": "benchwiz-0.1.0", "svg.fonttype": "none"}):
    fig, axes = plt.subplots(2, 1, figsize=(8.5, 5.5), layout="constrained")
    fig.suptitle("BenchWiz 0.1.0 observed timings", fontweight="bold")
    plot(axes[0], "commands.json", "Command startup · 50 samples", ["Version", "Help"])
    plot(axes[1], "io.json", "16 MiB sequential file I/O · 20 samples", ["Write + sync", "Read after write"])
    svg = io.StringIO()
    fig.savefig(svg, format="svg", metadata={"Date": None})
    (HERE / "timings.svg").write_text(
        "\n".join(line.rstrip() for line in svg.getvalue().splitlines()) + "\n",
        encoding="utf-8",
    )
