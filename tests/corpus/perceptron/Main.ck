mod Main

// The eight points are parted by a line, so the perceptron settles, at its 16th epoch, on the weights 3, 1 and -9 and
// all 8 samples are right.
// returns: 8
fn main() -> Int {
    let samples: List<Sample, Perceptron::batch> = [
        Sample { x1: 1, x2: 1, label: -1 },
        Sample { x1: 2, x2: 1, label: -1 },
        Sample { x1: 1, x2: 2, label: -1 },
        Sample { x1: 0, x2: 3, label: -1 },
        Sample { x1: 3, x2: 1, label: 1 },
        Sample { x1: 2, x2: 3, label: 1 },
        Sample { x1: 4, x2: 2, label: 1 },
        Sample { x1: 3, x2: 3, label: 1 }
    ];
    let model: Model = Perceptron::train(samples);
    Perceptron::correct(model, samples)
}
