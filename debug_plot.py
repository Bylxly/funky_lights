#!/usr/bin/env python3
"""
Visualisiert die FunkyLights Audio-Pipeline aus der debug.csv.
Zeigt alle Stufen übereinander, damit man sieht wo der Kick-Kontrast
verloren geht.

Aufruf:  python3 plot_debug.py debug.csv
"""

import csv
import matplotlib.pyplot as plt
import sys


def load(path):
    cols = {"raw_flux": [], "threshold": [], "after_threshold": [],
            "normalized": [], "final": [],
            "bass": [], "mid": [], "high": [], "drop": []}
    with open(path) as f:
        reader = csv.DictReader(f)
        for row in reader:
            for k in cols:
                try:
                    cols[k].append(float(row[k]))
                except (ValueError, KeyError):
                    cols[k].append(0.0)
    return cols


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "debug.csv"
    cols = load(path)
    frames = range(len(cols["raw_flux"]))

    fig, axes = plt.subplots(4, 1, figsize=(14, 12), sharex=True)

    # 1) Roher Flux + Schwellwert – zeigt ob Kicks über den Threshold ragen
    axes[0].plot(frames, cols["raw_flux"], label="raw_flux", linewidth=0.8)
    axes[0].plot(frames, cols["threshold"], label="threshold",
                 linewidth=1.0, linestyle="--", color="red")
    axes[0].set_title("Stufe 1: Roher Flux vs. Schwellwert")
    axes[0].set_ylabel("Flux")
    axes[0].legend(loc="upper right")
    axes[0].grid(True, alpha=0.3)

    # 2) Nach Schwellwert + normalisiert – zeigt Effekt der Normalisierung
    axes[1].plot(frames, cols["after_threshold"], label="after_threshold",
                 linewidth=0.8, color="green")
    axes[1].plot(frames, cols["normalized"], label="normalized",
                 linewidth=0.8, color="orange")
    axes[1].set_title("Stufe 2: Nach Schwellwert + Normalisiert")
    axes[1].set_ylabel("Wert")
    axes[1].legend(loc="upper right")
    axes[1].grid(True, alpha=0.3)

    # 3) Finaler Wert – was die Lampe bekommt
    axes[2].plot(frames, cols["final"], label="final (zur Lampe)",
                 linewidth=0.9, color="purple")
    axes[2].set_title("Stufe 3: Finaler Wert (nach Smoothing)")
    axes[2].set_ylabel("Helligkeit 0-1")
    axes[2].set_ylim(-0.05, 1.05)
    axes[2].legend(loc="upper right")
    axes[2].grid(True, alpha=0.3)

    # 4) Die übrigen Bänder (0, wenn die Aufnahme sie noch nicht enthält)
    for band, color in (("bass", "blue"), ("mid", "green"), ("high", "orange")):
        axes[3].plot(frames, cols[band], label=band, linewidth=0.9, color=color)
    axes[3].set_title("Bass, Mitten und Höhen (zur Lampe)")
    axes[3].set_ylabel("Helligkeit 0-1")
    axes[3].set_xlabel("Frame")
    axes[3].set_ylim(-0.05, 1.05)
    axes[3].legend(loc="upper right")
    axes[3].grid(True, alpha=0.3)

    # Erkannte Drops als rote Linie in allen Diagrammen
    drops = [f for f in frames if cols["drop"][f] > 0]
    for ax in axes:
        for f in drops:
            ax.axvline(f, color="red", linewidth=1.5, alpha=0.7)

    plt.tight_layout()
    out = "debug_plot.png"
    plt.savefig(out, dpi=120)
    print(f"Gespeichert als {out}")

    print(f"Erkannte Drops: {len(drops)}" + (f" (Frames {drops})" if drops else ""))

    # Ein paar Kennzahlen zur Diagnose
    fin = cols["final"]
    nonzero = [v for v in fin if v > 0.01]
    if nonzero:
        print(f"\nFinaler Wert – Statistik:")
        print(f"  Maximum:        {max(fin):.3f}")
        print(f"  Durchschnitt:   {sum(fin)/len(fin):.3f}")
        print(f"  Anteil > 0.5:   {100*sum(1 for v in fin if v>0.5)/len(fin):.1f}%")
        print(f"  Anteil > 0.01:  {100*len(nonzero)/len(fin):.1f}%")


if __name__ == "__main__":
    main()