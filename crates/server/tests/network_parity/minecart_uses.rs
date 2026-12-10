use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::Direction;
use calcite_protocol::play::{self, ClickInput, ContainerClick};

use super::boats::{run, use_on};
use super::commands::step_ticks;
use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::sight::punch;
use super::spawned::{last_spawned, type_id};

const SETTLE: Duration = Duration::from_millis(1500);
const CARTS: [&str; 5] = ["minecraft:minecart", "minecraft:chest_minecart", "minecraft:furnace_minecart", "minecraft:hopper_minecart", "minecraft:tnt_minecart"];
const SAVED: &[&str] = &["Pos", "Motion", "Rotation", "CustomName", "Passengers[0].id"];
const TOP: [f32; 3] = [0.5, 1.0, 0.5];
const HOPPER_SLOT: i16 = 0;
const HOTBAR_AFTER_HOPPER: i16 = 32;

const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamemode survival",
    "tp @s 0.5 -60 8.5 180 0",
    "tick freeze",
    "fill 0 -60 0 10 -60 0 minecraft:rail[shape=east_west]",
    "fill 0 -60 3 10 -60 3 minecraft:rail[shape=east_west]",
    "setblock 5 -60 3 minecraft:detector_rail[shape=east_west]",
    "setblock 5 -60 4 minecraft:comparator[facing=north]",
    "fill 0 -60 -3 6 -60 -3 minecraft:rail[shape=east_west]",
    "setblock 3 -60 -3 minecraft:activator_rail[shape=east_west]",
    "setblock 3 -61 -3 minecraft:redstone_block",
];

const COMMAND_CART: &str = "minecraft:command_block_minecart";
const COMMAND_CART_ITEM: &str = r#"minecraft:command_block_minecart[entity_data={id:"minecraft:command_block_minecart",Command:"say placed"}]"#;
const COMMAND_CART_CHECK: &str = r#"tellraw @s {"nbt":"Command","entity":"@e[type=command_block_minecart]"}"#;

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "minecart-uses", &[(OPERATOR, uses)])
}

fn show_saved(session: &mut Session, selector: &str) {
    for key in SAVED {
        run(session, &format!(r#"tellraw @s {{"nbt":"{key}","entity":"{selector}"}}"#));
    }
}

fn uses(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.scattered_drops = true;
    for kind in CARTS.into_iter().chain([COMMAND_CART]) {
        session.transcript.hidden_mover_kinds.push(type_id(kind));
    }
    for command in SETUP {
        run(session, command);
    }
    let clicks = Sequence::default();
    placing(session, &clicks);
    breaking(session);
    detecting(session);
    activating(session);
    riding(session);
    pushing(session);
    unleashing(session);
    containers(session);
    sucking(session);
    fueling(session);
    dispensing(session);
    run(session, "kill @e[type=item]");
    run(session, "tick unfreeze");
}

fn placing(session: &mut Session, clicks: &Sequence) {
    run(session, r#"item replace entity @s weapon.mainhand with minecraft:minecart[custom_name="Trolley"] 2"#);
    run(session, "tp @s 2.5 -60 1.5 180 45");
    session.step("places a minecart on the rail", &[clicks.click(MAIN_HAND, [2, -60, 0], Direction::Up, TOP)], SETTLE);
    session.step("can't place one on grass", &[clicks.click(MAIN_HAND, [2, -61, 1], Direction::Up, TOP)], SETTLE);
    show_saved(session, "@e[type=minecart,limit=1]");
    run(session, "kill @e[type=minecart]");
    run(session, &format!("item replace entity @s weapon.mainhand with {COMMAND_CART_ITEM}"));
    session.step("an operator's command block minecart keeps its entity data", &[clicks.click(MAIN_HAND, [2, -60, 0], Direction::Up, TOP)], SETTLE);
    run(session, COMMAND_CART_CHECK);
    run(session, "kill @e[type=command_block_minecart]");
    run(session, "clear @s");
}

fn breaking(session: &mut Session) {
    run(session, "tp @s 2.5 -60 1.5 180 45");
    run(session, r#"summon minecraft:minecart 2.5 -60 0.5 {CustomName:"Wreck"}"#);
    let cart = last_spawned(session, "minecraft:minecart");
    for hit in 0..5 {
        session.step(&format!("punches the minecart ({hit})"), &[play::attack(cart), punch()], SETTLE);
    }
    run(session, r#"tellraw @s {"nbt":"Item","entity":"@e[type=item,limit=1,sort=nearest]"}"#);
    run(session, "kill @e[type=item]");
    run(session, r#"summon minecraft:chest_minecart 2.5 -60 0.5 {Items:[{Slot:4b,id:"minecraft:apple",count:3}]}"#);
    let chest = last_spawned(session, "minecraft:chest_minecart");
    run(session, "gamemode creative");
    session.step("breaks a chest minecart in creative", &[play::attack(chest), punch()], SETTLE);
    run(session, "gamemode survival");
    run(session, r#"tellraw @s {"nbt":"Item","entity":"@e[type=item,limit=1,sort=nearest]"}"#);
    run(session, "kill @e[type=item]");
}

fn detecting(session: &mut Session) {
    run(session, r#"summon minecraft:chest_minecart 3.5 -60 3.5 {Tags:["detected"],UUID:[I;3,3,3,2],Motion:[0.3d,0d,0d],Items:[{Slot:0b,id:"minecraft:stone",count:64},{Slot:1b,id:"minecraft:stone",count:64}]}"#);
    for _ in 0..8 {
        step_ticks(session, 1);
        run(session, r#"execute if block 5 -60 3 minecraft:detector_rail[powered=true] run tellraw @s {"text":"pressed"}"#);
    }
    run(session, "data merge entity @e[tag=detected,limit=1] {Items:[]}");
    run(session, "kill @e[tag=detected]");
    step_ticks(session, 22);
    run(session, r#"execute if block 5 -60 3 minecraft:detector_rail[powered=false] run tellraw @s {"text":"released"}"#);
    run(session, r#"summon minecraft:chest_minecart 5.5 -60 3.5 {Tags:["looted"],UUID:[I;3,3,3,3],LootTable:"minecraft:chests/simple_dungeon",LootTableSeed:7L}"#);
    step_ticks(session, 4);
    run(session, "data get entity @e[tag=looted,limit=1] Items");
    run(session, "data get entity @e[tag=looted,limit=1] LootTable");
    run(session, "data get block 5 -60 4 OutputSignal");
    run(session, "data merge entity @e[tag=looted,limit=1] {Items:[]}");
    run(session, "kill @e[tag=looted]");
    step_ticks(session, 22);
    run(session, r#"summon minecraft:command_block_minecart 5.5 -60 3.5 {Tags:["counted"],UUID:[I;3,3,3,4],SuccessCount:5}"#);
    step_ticks(session, 4);
    run(session, "data get block 5 -60 4 OutputSignal");
    run(session, "kill @e[tag=counted]");
    step_ticks(session, 22);
}

fn activating(session: &mut Session) {
    run(session, r#"summon minecraft:minecart 1.5 -60 -2.5 {Tags:["activated"],Motion:[0.3d,0d,0d],Passengers:[{id:"minecraft:pig",NoAI:1b,Silent:1b,UUID:[I;9,9,9,9],DeathLootTable:"minecraft:empty"}]}"#);
    run(session, r#"summon minecraft:hopper_minecart 1.5 -60 -2.5 {Tags:["disabled"],Motion:[0.3d,0d,0d]}"#);
    run(session, r#"summon minecraft:tnt_minecart 2.5 -60 -2.5 {Tags:["lit"],Motion:[0.2d,0d,0d]}"#);
    step_ticks(session, 6);
    show_saved(session, "@e[tag=activated,limit=1]");
    run(session, r#"tellraw @s [{"nbt":"Enabled","entity":"@e[tag=disabled,limit=1]"},{"nbt":"fuse","entity":"@e[tag=lit,limit=1]"}]"#);
    for tag in ["activated", "disabled", "lit"] {
        run(session, &format!("kill @e[tag={tag}]"));
    }
    run(session, "kill @e[type=pig]");
}

fn riding(session: &mut Session) {
    run(session, "tp @s 7.5 -60 1.5 180 0");
    run(session, r#"summon minecraft:minecart 7.5 -59.9375 0.5 {Tags:["ridden"]}"#);
    let cart = last_spawned(session, "minecraft:minecart");
    session.step("can't board while sneaking", &[use_on(cart, true)], SETTLE);
    run(session, "scoreboard objectives add carted minecraft.custom:minecraft.minecart_one_cm");
    session.step("boards the minecart", &[use_on(cart, false)], SETTLE);
    run(session, r#"tellraw @s {"score":{"name":"@s","objective":"carted"}}"#);
    show_saved(session, "@e[tag=ridden,limit=1]");
    run(session, r#"tellraw @s {"score":{"name":"@s","objective":"carted"}}"#);
    session.step("sneaks off", &[play::player_input(true)], SETTLE);
    session.step("stands up", &[play::player_input(false)], SETTLE);
    run(session, r#"tellraw @s {"nbt":"Pos","entity":"@s"}"#);
    run(session, r#"tellraw @s {"score":{"name":"@s","objective":"carted"}}"#);
    run(session, "kill @e[tag=ridden]");
    run(session, "tp @s 0.5 -60 8.5 180 0");
}

fn pushing(session: &mut Session) {
    run(session, r#"summon minecraft:minecart 0.5 -60 0.5 {Tags:["rammer"],Motion:[0.4d,0d,0d]}"#);
    run(session, r#"summon minecraft:minecart 3.5 -60 0.5 {Tags:["rammed"]}"#);
    run(session, r#"summon minecraft:pig 6.5 -60 0.5 {NoAI:1b,Silent:1b,UUID:[I;7,7,7,7],Tags:["passenger"],DeathLootTable:"minecraft:empty"}"#);
    run(session, r#"summon minecraft:furnace_minecart 9.5 -60 0.5 {Tags:["engine"],Motion:[-0.2d,0d,0d]}"#);
    for _ in 0..10 {
        step_ticks(session, 1);
        run(session, r#"tellraw @s [{"nbt":"Pos[0]","entity":"@e[tag=rammer,limit=1]"},{"nbt":"Pos[0]","entity":"@e[tag=rammed,limit=1]"},{"nbt":"Pos[0]","entity":"@e[tag=engine,limit=1]"},{"nbt":"Motion[0]","entity":"@e[tag=rammed,limit=1]"}]"#);
    }
    run(session, r#"execute as @e[tag=passenger] on vehicle run tellraw @a {"text":"aboard"}"#);
    for tag in ["rammer", "rammed", "passenger", "engine"] {
        run(session, &format!("kill @e[tag={tag}]"));
    }
}

fn unleashing(session: &mut Session) {
    run(session, "fill 0 -60 -6 8 -60 -6 minecraft:rail[shape=east_west]");
    run(session, "setblock 4 -60 -8 minecraft:oak_fence");
    run(session, r#"summon minecraft:pig 4.5 -60 -4.4 {NoAI:1b,Silent:1b,UUID:[I;7,7,7,8],Tags:["leashed"],DeathLootTable:"minecraft:empty",leash:[I;4,-60,-8]}"#);
    run(session, r#"summon minecraft:minecart 0.5 -60 -5.5 {Tags:["picker"],Motion:[0.4d,0d,0d]}"#);
    for _ in 0..12 {
        step_ticks(session, 1);
        run(session, r#"tellraw @s [{"nbt":"Pos","entity":"@e[tag=picker,limit=1]"},{"nbt":"Motion","entity":"@e[tag=picker,limit=1]"},{"nbt":"Pos","entity":"@e[tag=leashed,limit=1]"}]"#);
    }
    run(session, r#"execute as @e[tag=leashed] on vehicle run tellraw @a {"text":"aboard"}"#);
    run(session, r#"tellraw @s {"nbt":"leash","entity":"@e[tag=leashed,limit=1]"}"#);
    run(session, r#"tellraw @s {"nbt":"Item","entity":"@e[type=item,limit=1]"}"#);
    for tag in ["picker", "leashed"] {
        run(session, &format!("kill @e[tag={tag}]"));
    }
    run(session, "kill @e[type=leash_knot]");
}

fn container_click(session: &mut Session, label: &str, slot: i16) {
    let packet = play::container_click(&ContainerClick {
        container: session.transcript.container,
        state_id: session.transcript.state_id,
        slot,
        button: 0,
        input: ClickInput::Pickup,
        changed: Vec::new(),
        carried: None,
    });
    session.step(label, &[packet], SETTLE);
}

fn containers(session: &mut Session) {
    run(session, "tp @s 4.5 -60 9.5 180 0");
    run(session, r#"summon minecraft:chest_minecart 4.5 -60 7.5 {Tags:["stocked"],UUID:[I;3,3,3,3],CustomName:"Wagon",Items:[{Slot:2b,id:"minecraft:apple",count:5}]}"#);
    let chest = last_spawned(session, "minecraft:chest_minecart");
    session.step("opens the chest minecart", &[use_on(chest, false)], SETTLE);
    session.step("closes it", &[play::container_close(session.transcript.container)], SETTLE);
    run(session, "kill @e[tag=stocked]");
    run(session, r#"tellraw @s {"nbt":"Item","entity":"@e[type=item,limit=1]"}"#);
    run(session, "kill @e[type=item]");
    run(session, r#"summon minecraft:hopper_minecart 4.5 -60 7.5 {Tags:["funnel"],UUID:[I;3,3,3,4],Items:[{Slot:0b,id:"minecraft:apple",count:2}]}"#);
    let hopper = last_spawned(session, "minecraft:hopper_minecart");
    session.step("opens the hopper minecart", &[use_on(hopper, false)], SETTLE);
    container_click(session, "takes the apples", HOPPER_SLOT);
    container_click(session, "puts them in the hotbar", HOTBAR_AFTER_HOPPER);
    session.step("closes it", &[play::container_close(session.transcript.container)], SETTLE);
    run(session, r#"tellraw @s {"nbt":"Items","entity":"@e[tag=funnel,limit=1]"}"#);
    run(session, "kill @e[tag=funnel]");
    run(session, "clear @s");
}

fn sucking(session: &mut Session) {
    run(session, "tp @s 0.5 -60 8.5 180 0");
    run(session, r#"summon minecraft:hopper_minecart 1.5 -60 0.5 {Tags:["sucker"],UUID:[I;3,3,3,5],Motion:[0.2d,0d,0d]}"#);
    run(session, r#"summon minecraft:item 3.5 -60 0.5 {Item:{id:"minecraft:apple",count:2}}"#);
    run(session, r#"summon minecraft:item 3.5 -59 0.5 {Item:{id:"minecraft:apple",count:3}}"#);
    step_ticks(session, 8);
    run(session, r#"tellraw @s {"nbt":"Items","entity":"@e[tag=sucker,limit=1]"}"#);
    run(session, "data merge entity @e[tag=sucker,limit=1] {Items:[]}");
    run(session, "kill @e[tag=sucker]");
    run(session, "kill @e[type=item]");
}

fn fueling(session: &mut Session) {
    run(session, "tp @s 4.5 -60 1.5 180 0");
    run(session, "item replace entity @s weapon.mainhand with minecraft:coal 2");
    run(session, r#"summon minecraft:furnace_minecart 4.5 -60 0.5 {Tags:["stoked"]}"#);
    let furnace = last_spawned(session, "minecraft:furnace_minecart");
    session.step("feeds the furnace minecart", &[use_on(furnace, false)], SETTLE);
    run(session, r#"tellraw @s [{"nbt":"Fuel","entity":"@e[tag=stoked,limit=1]"},{"nbt":"PushX","entity":"@e[tag=stoked,limit=1]"},{"nbt":"PushZ","entity":"@e[tag=stoked,limit=1]"}]"#);
    step_ticks(session, 8);
    show_saved(session, "@e[tag=stoked,limit=1]");
    run(session, r#"tellraw @s [{"nbt":"Fuel","entity":"@e[tag=stoked,limit=1]"},{"nbt":"PushX","entity":"@e[tag=stoked,limit=1]"}]"#);
    run(session, "kill @e[tag=stoked]");
    run(session, "clear @s");
}

fn dispensing(session: &mut Session) {
    run(session, "setblock 0 -60 6 minecraft:dispenser[facing=east]");
    run(session, "setblock 1 -60 6 minecraft:rail[shape=east_west]");
    run(session, r#"item replace block 0 -60 6 container.0 with minecraft:chest_minecart[custom_name="Crate"]"#);
    run(session, "setblock 0 -60 10 minecraft:dispenser[facing=east]");
    run(session, "item replace block 0 -60 10 container.0 with minecraft:tnt_minecart");
    run(session, "setblock 0 -60 12 minecraft:dispenser[facing=east]");
    run(session, "setblock 1 -60 12 minecraft:rail[shape=east_west]");
    run(session, &format!("item replace block 0 -60 12 container.0 with {COMMAND_CART_ITEM}"));
    run(session, "setblock 0 -59 6 minecraft:redstone_block");
    run(session, "setblock 0 -59 10 minecraft:redstone_block");
    run(session, "setblock 0 -59 12 minecraft:redstone_block");
    step_ticks(session, 5);
    run(session, COMMAND_CART_CHECK);
    run(session, "kill @e[type=command_block_minecart]");
    show_saved(session, "@e[type=chest_minecart,limit=1]");
    run(session, r#"tellraw @s {"nbt":"Item","entity":"@e[type=item,limit=1]"}"#);
    run(session, "kill @e[type=chest_minecart]");
    run(session, "kill @e[type=item]");
}
