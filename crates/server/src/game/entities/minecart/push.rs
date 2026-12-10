use calcite_java::mth;

const MIN_DISTANCE: f32 = 1.0e-4;
const PUSH_SCALE: f32 = 0.1;
const HALF: f64 = 0.5;
const PUSHER_SHARE: f64 = 4.0;
const ALIGNED: f32 = 0.8;
const SLOWED: [f64; 3] = [0.2, 1.0, 0.2];
const DRAGGED: [f64; 3] = [0.95, 1.0, 0.95];
const KEPT: [f64; 3] = [1.0, 1.0, 1.0];

#[derive(Clone, Copy, Debug)]
pub struct Cart {
    pub position: [f64; 3],
    pub delta: [f64; 3],
    pub y_rot: f32,
    pub furnace: bool,
}

impl Cart {
    pub fn at(position: [f64; 3]) -> Cart {
        Cart { position, delta: [0.0; 3], y_rot: 0.0, furnace: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub scale: [f64; 3],
    pub add: Option<[f64; 3]>,
}

impl Change {
    fn added(add: [f64; 3]) -> Change {
        Change { scale: KEPT, add: Some(add) }
    }

    pub fn apply(&self, delta: [f64; 3]) -> [f64; 3] {
        let scaled = [0, 1, 2].map(|axis| delta[axis] * self.scale[axis]);
        match self.add {
            Some(add) => [0, 1, 2].map(|axis| scaled[axis] + add[axis]),
            None => scaled,
        }
    }
}

pub fn pushes_on_cart(target: [f64; 3], pusher: [f64; 3]) -> Option<[f64; 2]> {
    let (mut xa, mut za) = (pusher[0] - target[0], pusher[2] - target[2]);
    let mut distance = xa * xa + za * za;
    if distance < f64::from(MIN_DISTANCE) {
        return None;
    }
    distance = distance.sqrt();
    xa /= distance;
    za /= distance;
    let strength = (1.0 / distance).min(1.0);
    xa *= strength;
    za *= strength;
    xa *= f64::from(PUSH_SCALE);
    za *= f64::from(PUSH_SCALE);
    Some([xa * HALF, za * HALF])
}

pub fn cart_shove(target: &Cart, pusher: [f64; 3], pusher_cart: Option<&Cart>, experimental: bool) -> Option<[Option<Change>; 2]> {
    let [xa, za] = pushes_on_cart(target.position, pusher)?;
    let Some(other) = pusher_cart else {
        return Some([Some(Change::added([-xa, 0.0, -za])), Some(Change::added([xa / PUSHER_SHARE, 0.0, za / PUSHER_SHARE]))]);
    };
    if !experimental && !aligned(target, other) {
        return Some([None, None]);
    }
    let (movement, theirs) = (target.delta, other.delta);
    let changes = if other.furnace && !target.furnace {
        [Change { scale: SLOWED, add: Some([theirs[0] - xa, 0.0, theirs[2] - za]) }, Change { scale: DRAGGED, add: None }]
    } else if !other.furnace && target.furnace {
        [Change { scale: DRAGGED, add: None }, Change { scale: SLOWED, add: Some([movement[0] + xa, 0.0, movement[2] + za]) }]
    } else {
        let (xdd, zdd) = ((theirs[0] + movement[0]) / 2.0, (theirs[2] + movement[2]) / 2.0);
        [Change { scale: SLOWED, add: Some([xdd - xa, 0.0, zdd - za]) }, Change { scale: SLOWED, add: Some([xdd + xa, 0.0, zdd + za]) }]
    };
    Some(changes.map(Some))
}

fn aligned(target: &Cart, other: &Cart) -> bool {
    let direction = normalize([other.position[0] - target.position[0], 0.0, other.position[2] - target.position[2]]);
    let angle = f64::from(target.y_rot * mth::DEG_TO_RAD);
    let facing = normalize([f64::from(mth::cos(angle)), 0.0, f64::from(mth::sin(angle))]);
    let dot = (direction[0] * facing[0] + direction[1] * facing[1] + direction[2] * facing[2]).abs();
    dot >= f64::from(ALIGNED)
}

fn normalize(vector: [f64; 3]) -> [f64; 3] {
    let length = vector.iter().map(|axis| axis * axis).sum::<f64>().sqrt();
    if length < f64::from(1.0e-5_f32) { [0.0; 3] } else { vector.map(|axis| axis / length) }
}
