use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::Direction;

use super::commands::{run, step_ticks};
use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "redstone-experiments";
const SETTLE: Duration = Duration::from_millis(1200);
const TOP: [f32; 3] = [0.5, 0.2, 0.5];
const SCENE: &[&str] = &["datapack list enabled", "gamerule random_tick_speed 0", "tp @s 0.5 -60 0.5 180 60", "tick freeze"];

struct Circuit {
    build: &'static [&'static str],
    on: &'static [&'static str],
    on_ticks: u64,
    off: &'static [&'static str],
    off_ticks: u64,
}

const CIRCUITS: &[Circuit] = &[
    Circuit {
        build: &["fill 2 -60 3 12 -60 3 redstone_wire", "setblock 13 -60 3 redstone_lamp"],
        on: &["setblock 1 -60 3 redstone_block"],
        on_ticks: 2,
        off: &["setblock 1 -60 3 air"],
        off_ticks: 6,
    },
    Circuit {
        build: &[
            "setblock 2 -60 6 stone",
            "setblock 2 -59 6 redstone_wire",
            "fill 3 -60 6 6 -60 6 redstone_wire",
            "fill 4 -60 5 4 -60 8 redstone_wire",
            "setblock 5 -60 7 stone",
            "setblock 5 -59 7 redstone_wire",
            "setblock 7 -60 6 redstone_lamp",
        ],
        on: &["setblock 1 -59 6 redstone_block"],
        on_ticks: 2,
        off: &["setblock 1 -59 6 air"],
        off_ticks: 6,
    },
    Circuit {
        build: &[
            "setblock 2 -60 10 sticky_piston[facing=east]",
            "setblock 3 -60 10 slime_block",
            "setblock 3 -60 11 stone",
            "setblock 6 -60 10 piston[facing=up]",
            "setblock 7 -59 10 redstone_block",
        ],
        on: &["setblock 1 -60 10 redstone_block", "setblock 5 -60 10 stone"],
        on_ticks: 4,
        off: &["setblock 1 -60 10 air", "setblock 7 -59 10 air", "setblock 5 -60 10 air"],
        off_ticks: 4,
    },
    Circuit {
        build: &["setblock 1 -60 14 redstone_wire", "setblock 0 -60 14 redstone_lamp", "setblock 3 -60 14 observer[facing=west]"],
        on: &["setblock 2 -60 14 observer[facing=east]"],
        on_ticks: 8,
        off: &["setblock 2 -60 14 air"],
        off_ticks: 4,
    },
    Circuit {
        build: &[
            "setblock 2 -60 18 stone",
            "setblock 3 -60 18 redstone_wall_torch[facing=east]",
            "setblock 4 -60 18 repeater[facing=west,delay=2]",
            "setblock 5 -60 18 redstone_wire",
            "setblock 6 -60 18 comparator[facing=west]",
            "setblock 7 -60 18 redstone_wire",
            "setblock 8 -60 18 redstone_lamp",
        ],
        on: &["setblock 1 -60 18 redstone_block"],
        on_ticks: 8,
        off: &["setblock 1 -60 18 air"],
        off_ticks: 8,
    },
    Circuit {
        build: &[
            "setblock 4 -60 30 piston[facing=east]",
            "setblock 5 -60 30 stone",
            "setblock 7 -60 30 cobblestone",
            "setblock 8 -60 30 piston[facing=west]",
            "fill 4 -60 31 4 -60 33 redstone_wire",
            "fill 8 -60 31 8 -60 33 redstone_wire",
            "fill 5 -60 33 7 -60 33 redstone_wire",
        ],
        on: &["setblock 6 -60 34 redstone_block"],
        on_ticks: 4,
        off: &["setblock 6 -60 34 air"],
        off_ticks: 4,
    },
    Circuit {
        build: &[
            "setblock 18 -60 28 piston[facing=south]",
            "setblock 18 -60 29 stone",
            "setblock 18 -60 31 cobblestone",
            "setblock 18 -60 32 piston[facing=north]",
            "fill 15 -60 28 17 -60 28 redstone_wire",
            "fill 15 -60 32 17 -60 32 redstone_wire",
            "fill 15 -60 29 15 -60 31 redstone_wire",
        ],
        on: &["setblock 14 -60 30 redstone_block"],
        on_ticks: 4,
        off: &["setblock 14 -60 30 air"],
        off_ticks: 4,
    },
    Circuit {
        build: &[
            "setblock 32 -60 30 piston[facing=west]",
            "setblock 31 -60 30 stone",
            "setblock 29 -60 30 cobblestone",
            "setblock 28 -60 30 piston[facing=east]",
            "fill 32 -60 27 32 -60 29 redstone_wire",
            "fill 28 -60 27 28 -60 29 redstone_wire",
            "fill 29 -60 27 31 -60 27 redstone_wire",
        ],
        on: &["setblock 30 -60 26 redstone_block"],
        on_ticks: 4,
        off: &["setblock 30 -60 26 air"],
        off_ticks: 4,
    },
    Circuit {
        build: &[
            "setblock 42 -60 32 piston[facing=north]",
            "setblock 42 -60 31 stone",
            "setblock 42 -60 29 cobblestone",
            "setblock 42 -60 28 piston[facing=south]",
            "fill 43 -60 32 45 -60 32 redstone_wire",
            "fill 43 -60 28 45 -60 28 redstone_wire",
            "fill 45 -60 29 45 -60 31 redstone_wire",
        ],
        on: &["setblock 46 -60 30 redstone_block"],
        on_ticks: 4,
        off: &["setblock 46 -60 30 air"],
        off_ticks: 4,
    },
];

const HANDLED: &[&str] = &[
    "setblock 2 -60 -3 lever[face=floor,facing=north]",
    "fill 3 -60 -3 6 -60 -3 redstone_wire",
    "setblock 7 -60 -3 redstone_lamp",
    "setblock 2 -60 -6 stone_button[face=floor,facing=north]",
    "setblock 3 -60 -6 redstone_wire",
    "setblock 4 -60 -6 piston[facing=east]",
    "setblock -2 -60 -3 redstone_wire",
];

const WINNERS: &[&str] = &[
    "execute if block 6 -60 30 stone run say west side won 0",
    "execute if block 6 -60 30 cobblestone run say east side won 0",
    "execute if block 18 -60 30 stone run say north side won 1",
    "execute if block 18 -60 30 cobblestone run say south side won 1",
    "execute if block 30 -60 30 stone run say east side won 2",
    "execute if block 30 -60 30 cobblestone run say west side won 2",
    "execute if block 42 -60 30 stone run say south side won 3",
    "execute if block 42 -60 30 cobblestone run say north side won 3",
];

const DISPENSER: &[&str] = &[
    r#"setblock -4 -60 4 dispenser[facing=up]{Items:[{Slot:0b,id:"minecraft:stone"},{Slot:1b,id:"minecraft:dirt"},{Slot:2b,id:"minecraft:sand"},{Slot:3b,id:"minecraft:gravel"},{Slot:4b,id:"minecraft:clay"},{Slot:5b,id:"minecraft:glass"},{Slot:6b,id:"minecraft:bricks"},{Slot:7b,id:"minecraft:andesite"},{Slot:8b,id:"minecraft:diorite"}]}"#,
];
const DISPENSER_PULSE: &[&str] = &["setblock -5 -60 4 redstone_block", "setblock -5 -60 4 air"];
const DISPENSER_TICKS: u64 = 5;
const DISPENSED: &[&str] = &["data get block -4 -60 4 Items", "kill @e[type=item]"];

const LEVER: [i32; 3] = [2, -60, -3];
const BUTTON: [i32; 3] = [2, -60, -6];
const LONE_WIRE: [i32; 3] = [-2, -60, -3];
const BUTTON_TICKS: u64 = 25;
const LEVER_TICKS: u64 = 6;

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, circuits)])
}

fn circuits(session: &mut Session) {
    run(session, SCENE);
    for circuit in CIRCUITS {
        run(session, circuit.build);
        run(session, circuit.on);
        step_ticks(session, circuit.on_ticks);
        run(session, circuit.off);
        step_ticks(session, circuit.off_ticks);
    }
    run(session, WINNERS);
    handled(session);
    run(session, DISPENSER);
    for _ in 0..3 {
        run(session, DISPENSER_PULSE);
        step_ticks(session, DISPENSER_TICKS);
    }
    run(session, DISPENSED);
    run(session, &["tick unfreeze"]);
}

fn handled(session: &mut Session) {
    let clicks = Sequence::default();
    run(session, HANDLED);
    session.step("flips the lever on", &[clicks.click(MAIN_HAND, LEVER, Direction::Up, TOP)], SETTLE);
    step_ticks(session, LEVER_TICKS);
    session.step("flips the lever off", &[clicks.click(MAIN_HAND, LEVER, Direction::Up, TOP)], SETTLE);
    step_ticks(session, LEVER_TICKS);
    session.step("presses the button", &[clicks.click(MAIN_HAND, BUTTON, Direction::Up, TOP)], SETTLE);
    step_ticks(session, BUTTON_TICKS);
    session.step("toggles a lone wire", &[clicks.click(MAIN_HAND, LONE_WIRE, Direction::Up, TOP)], SETTLE);
}
