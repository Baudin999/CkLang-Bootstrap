mod Perceptron

// The two sides of the line: a point on the line or above it is on side 1, and one under it on side -1.
const above: Int = 1;
const under: Int = -1;

// Training stops after twenty epochs whether or not it settled.
const epochs: Int = 20;

impl Classifier<Model> {
    fn predict(model: Model, sample: Sample) -> Int {
        let weighed: Int = model.w1::<Int> * sample.x1::<Int> + model.w2::<Int> * sample.x2::<Int>;
        if weighed + model.bias::<Int> >= 0 { above } else { under }
    }

    fn correct(model: Model, samples: Samples) -> Int {
        let mut right: Int = 0;
        for sample in samples {
            if model.predict(sample) == sample.label::<Int> {
                mut right with right + 1;
            }
        }
        right
    }
}

// Each epoch walks the samples and nudges the weights toward every one it gets wrong. Training stops at the first
// epoch with no mistake.
fn train(samples: Samples) -> Model {
    let mut w1: Int = 0;
    let mut w2: Int = 0;
    let mut bias: Int = 0;
    let mut mistakes: Int = 1;
    while<epochs> mistakes > 0 {
        mut mistakes with 0;
        for sample in samples {
            let model: Model = Model { w1: w1::<i32>, w2: w2::<i32>, bias: bias::<i32> };
            let label: Int = sample.label::<Int>;
            if model.predict(sample) != label {
                mut w1 with w1 + label * sample.x1::<Int>;
                mut w2 with w2 + label * sample.x2::<Int>;
                mut bias with bias + label;
                mut mistakes with mistakes + 1;
            }
        }
    }
    Model { w1: w1::<i32>, w2: w2::<i32>, bias: bias::<i32> }
}

// Two points on either side of the y axis. The first epoch puts both on side 1 and nudges the weights by the second,
// to 1, 0 and -1; the second epoch puts each on its own side, so training settles and both are right.
test fn training_parts_two_points_on_either_side_of_a_line() -> Unit {
    let pair: Samples = [Sample { x1: 1, x2: 0, label: 1 }, Sample { x1: -1, x2: 0, label: -1 }];
    Assert::that(train(pair).correct(pair) == 2)
}
