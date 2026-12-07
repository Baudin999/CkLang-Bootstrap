mod Perceptron

// The two sides of the line: a point on the line or above it is on side 1, and one under it on side -1.
const above: Int = 1;
const under: Int = -1;

// Training reads at most eight samples, and stops after twenty epochs whether or not it settled.
const batch: Int = 8;
const epochs: Int = 20;

record Sample { x1: Int, x2: Int, label: Int }

record Model { w1: Int, w2: Int, bias: Int }

type Samples = List<Sample, batch>

trait Classifier<T> {
    fn predict(model: T, sample: Sample) -> Int
    fn correct(model: T, samples: Samples) -> Int
}

impl Classifier<Model> {
    fn predict(model: Model, sample: Sample) -> Int {
        if (model.w1 * sample.x1 + model.w2 * sample.x2) + model.bias >= 0 { above } else { under }
    }

    fn correct(model: Model, samples: Samples) -> Int {
        let mut right: Int = 0;
        for sample in samples {
            if model.predict(sample) == sample.label {
                mut right with right + 1;
            }
        }
        right
    }
}

// Each epoch walks the samples and nudges the model toward every one it gets wrong. Training stops at the first
// epoch with no mistake.
fn train(samples: Samples) -> Model {
    let mut model: Model = Model { w1: 0, w2: 0, bias: 0 };
    let mut mistakes: Int = 1;
    while<epochs> mistakes > 0 {
        mut mistakes with 0;
        for sample in samples {
            if model.predict(sample) != sample.label {
                mut model with Model {
                    w1: model.w1 + sample.label * sample.x1,
                    w2: model.w2 + sample.label * sample.x2,
                    bias: model.bias + sample.label
                };
                mut mistakes with mistakes + 1;
            }
        }
    }
    model
}
