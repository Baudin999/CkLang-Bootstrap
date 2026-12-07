mod Perceptron

// Training reads at most eight samples, and stops after twenty epochs whether or not it settled.
const batch: Int = 8;
const epochs: Int = 20;

record Sample { x1: Int, x2: Int, label: Int }

record Model { w1: Int, w2: Int, bias: Int }

fn predict(model: Model, sample: Sample) -> Int {
    if (model.w1 * sample.x1 + model.w2 * sample.x2) + model.bias >= 0 { 1 } else { -1 }
}

// Each epoch walks the samples and nudges the model toward every one it gets wrong. Training stops at the first
// epoch with no mistake.
fn train(samples: List<Sample, batch>) -> Model {
    let mut model: Model = Model { w1: 0, w2: 0, bias: 0 };
    let mut mistakes: Int = 1;
    while<epochs> mistakes > 0 {
        mut mistakes with 0;
        for sample in samples {
            if predict(model, sample) != sample.label {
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

fn correct(model: Model, samples: List<Sample, batch>) -> Int {
    let mut right: Int = 0;
    for sample in samples {
        if predict(model, sample) == sample.label {
            mut right with right + 1;
        }
    }
    right
}
