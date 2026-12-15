"""Fit swing clearance to dense synthetic terrain profiles. Standard library only.
Run python engine/crates/body/tools/fit_clearance.py from the workspace root.
"""
import math
import random


def sample(rng):
    # A continuous mound, a raised stone, or a step up/down on a sloping path.
    kind = rng.randrange(3)
    h = rng.uniform(0.02, 0.26)
    middle = rng.uniform(0.1, 0.9)
    width = rng.uniform(0.09, 0.39)
    slope = rng.uniform(-0.2, 0.2)
    if rng.random() < 0.5:
        h = -h

    def ground(u):
        distance = abs(u - middle) / width
        shape = (max(0, 1 - distance**2), float(distance <= 1), float(u >= middle))[kind]
        return slope * u + h * shape

    a, b = ground(0), ground(1)

    def lift(t):
        u = t * t * (3 - 2 * t)
        return (ground(u) - (a + (b - a) * u)) / (4 * t * (1 - t))

    # Teacher inspects the interior of a full trajectory, ignoring the
    # singularity right at takeoff/touchdown. Poses are visual, bounded.
    teacher = max(0, min(0.45, max(lift(i/120) for i in range(10, 111))))
    probes = [lift(i / 6) for i in range(1, 6)]
    peak = max(0, max(probes))
    features = (peak, max(0, -min(probes)), abs(b - a), sum(abs(x) for x in probes)/5)
    return features, teacher


def predict(row, w):
    x, y = row
    return min(0.45, max(x[0], sum(a*b for a, b in zip(x, w))))


def main():
    rng = random.Random(3051)
    train = [sample(rng) for _ in range(12000)]
    test = [sample(rng) for _ in range(3000)]
    # Ordinary least squares on four features, coordinate descent.
    w = [1., 0., 0., 0.]
    for _ in range(60):
        for j in range(len(w)):
            w[j] = 0.
            w[j] = sum(x[j]*(y-sum(f*c for f,c in zip(x,w))) for x,y in train) / sum(x[j]**2 for x,y in train)
    print("Weights", [round(k, 6) for k in w])
    for name, weights in [("raw probes", [1,0,0,0]), ("fitted", w)]:
        rmse = math.sqrt(sum((predict(row, weights)-row[1])**2 for row in test) / len(test))
        print(f"{name} held-out RMSE {rmse*100:.3f} cm")


if __name__ == "__main__":
    main()
