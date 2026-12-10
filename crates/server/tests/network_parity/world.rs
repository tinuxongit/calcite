use std::fs;
use std::ops::RangeInclusive;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use calcite_nbt::{Accounter, Tag, read_named, write_named};
use calcite_parity::{previous_vanilla_server, vanilla_server};
use calcite_vanilla::Vanilla;
use calcite_world::{ChunkStorage, LevelData};

use super::MANIFEST_DIR;
use super::pair::free_port;
use super::tape::shelf;

const GENERATION_PROPERTIES: &str = concat!(
    "level-seed=12345\n",
    "difficulty=peaceful\n",
    "online-mode=false\n",
    "server-ip=127.0.0.1\n",
    "sync-chunk-writes=false\n",
);
const SETUP_COMMANDS: &str = concat!(
    "gamerule spawn_mobs false\n",
    "gamerule advance_time false\n",
    "gamerule advance_weather false\n",
    "gamerule respawn_radius 0\n",
);
const FLAT_TYPE: &str = "level-type=minecraft\\:flat\ngenerate-structures=false\n";
const NOISE_TYPE: &str = "level-type=minecraft\\:normal\ngenerate-structures=true\n";
const FLAT_FORCED: &str = concat!(
    "forceload add -240 -240 -113 127\n",
    "forceload add -112 -240 15 127\n",
    "forceload add 16 -240 127 127\n",
);
const NOISE_FORCED: &str = "forceload add ~-56 ~-56 ~56 ~56\n";
const PORTAL_FORCED: &str = concat!(
    "forceload add -240 -240 -113 127\n",
    "forceload add -112 -240 15 127\n",
    "forceload add 16 -240 127 127\n",
    "execute in minecraft:the_nether run forceload add -96 -96 95 95\n",
    "execute in minecraft:the_end run forceload add -144 -144 159 -1\n",
    "execute in minecraft:the_end run forceload add -144 0 159 159\n",
);
const NETHER_FULL_CHUNKS: RangeInclusive<i32> = -6..=5;
const NOISE_FULL_RADIUS: i32 = 5;
const FINISH_COMMANDS: &str = "forceload remove all\nexecute in minecraft:the_nether run forceload remove all\nexecute in minecraft:the_end run forceload remove all\nstop\n";
const OVERWORLD_REGIONS: &str = "dimensions/minecraft/overworld/region";
const NETHER_REGIONS: &str = "dimensions/minecraft/the_nether/region";
const GENERATION_TIME: Duration = Duration::from_secs(30);
const NOISE_GENERATION_TIME: Duration = Duration::from_secs(120);
const PORTAL_GENERATION_TIME: Duration = Duration::from_secs(90);
const STARTUP_LIMIT: Duration = Duration::from_secs(180);
pub const FULL_CHUNKS: RangeInclusive<i32> = -17..=9;
const COMPLETE_MARKER: &str = "complete";
pub const WORLDS: &str = "worlds";
const LOCK_SUFFIX: &str = ".lock";
const PROCESSES: &str = "/proc";
const LOCK_WAIT: Duration = Duration::from_millis(500);
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
const DRAGON_FIGHT: &str = "dimensions/minecraft/the_end/data/minecraft/ender_dragon_fight.dat";
const DRAGON_KILLED: [(&str, i8); 3] = [("needs_state_scanning", 0), ("dragon_killed", 1), ("previously_killed", 1)];
const FLAT: Recipe = Recipe {
    name: "world",
    release: Release::Current,
    kind: FLAT_TYPE,
    forced: FLAT_FORCED,
    full: Full::Square(FULL_CHUNKS),
    time: GENERATION_TIME,
    settle: |_| {},
};
const NOISE: Recipe = Recipe {
    name: "structured-noise-world",
    release: Release::Current,
    kind: NOISE_TYPE,
    forced: NOISE_FORCED,
    full: Full::AroundSpawn(NOISE_FULL_RADIUS),
    time: NOISE_GENERATION_TIME,
    settle: |_| {},
};
const PORTAL: Recipe = Recipe {
    name: "portal-world",
    release: Release::Current,
    kind: FLAT_TYPE,
    forced: PORTAL_FORCED,
    full: Full::Square(FULL_CHUNKS),
    time: PORTAL_GENERATION_TIME,
    settle: settle_portal,
};
const PREVIOUS_NOISE: Recipe = Recipe {
    name: "previous-release-noise-world",
    release: Release::Previous,
    kind: NOISE_TYPE,
    forced: NOISE_FORCED,
    full: Full::AroundSpawn(NOISE_FULL_RADIUS),
    time: NOISE_GENERATION_TIME,
    settle: |_| {},
};
static GENERATING: Mutex<()> = Mutex::new(());

struct Recipe {
    name: &'static str,
    release: Release,
    kind: &'static str,
    forced: &'static str,
    full: Full,
    time: Duration,
    settle: fn(&Path),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum World {
    Flat,
    Noise,
    Portal,
    PreviousNoise,
}

#[derive(Clone, Copy)]
enum Release {
    Current,
    Previous,
}

struct CacheLock(PathBuf);

impl CacheLock {
    fn take(dir: &Path) -> CacheLock {
        let mut name = dir.file_name().expect("a cache has a name").to_os_string();
        name.push(LOCK_SUFFIX);
        let lock = dir.with_file_name(name);
        let claim = lock.with_extension(process::id().to_string());
        fs::write(&claim, process::id().to_string()).expect("the cache lock claim is writable");
        loop {
            match fs::hard_link(&claim, &lock) {
                Ok(()) => break,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    let holder = fs::read_to_string(&lock).unwrap_or_default();
                    if Path::new(PROCESSES).join(holder.trim()).exists() {
                        thread::sleep(LOCK_WAIT);
                    } else {
                        release(&lock);
                    }
                }
                Err(error) => panic!("the cache lock can't be taken: {error}"),
            }
        }
        release(&claim);
        CacheLock(lock)
    }
}

impl Drop for CacheLock {
    fn drop(&mut self) {
        release(&self.0);
    }
}

fn release(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != ErrorKind::NotFound
    {
        eprintln!("the cache lock {} can't be removed: {error}", path.display());
    }
}

impl World {
    fn recipe(self) -> &'static Recipe {
        match self {
            World::Flat => &FLAT,
            World::Noise => &NOISE,
            World::Portal => &PORTAL,
            World::PreviousNoise => &PREVIOUS_NOISE,
        }
    }

    pub fn generated(self) -> PathBuf {
        cached(self.recipe()).join("world")
    }

    pub fn generation(self) -> Vec<u8> {
        fs::read(cached(self.recipe()).join(COMPLETE_MARKER)).expect("a generated world has its marker")
    }
}

fn settle_portal(world: &Path) {
    check_square(world, NETHER_REGIONS, NETHER_FULL_CHUNKS);
    settle_dragon_fight(world);
}

fn settle_dragon_fight(world: &Path) {
    let path = world.join(DRAGON_FIGHT);
    let compressed = fs::read(&path).expect("vanilla saved the dragon fight");
    let mut raw = Vec::new();
    GzDecoder::new(compressed.as_slice()).read_to_end(&mut raw).expect("the dragon fight is gzip");
    let mut root = read_named(&raw, &mut Accounter::unlimited()).expect("the dragon fight is NBT");
    let Some(Tag::Compound(data)) = root.get_mut("data") else {
        panic!("the dragon fight has no data");
    };
    for (key, value) in DRAGON_KILLED {
        data.insert(key.to_owned(), Tag::Byte(value));
    }
    let mut written = Vec::new();
    write_named(&root, &mut written);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&written).expect("gzip writes to memory");
    fs::write(&path, encoder.finish().expect("gzip finishes")).expect("the dragon fight is writable");
}

#[derive(Debug)]
enum Full {
    Square(RangeInclusive<i32>),
    AroundSpawn(i32),
}

fn generation_id() -> String {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("the clock is past 1970").as_nanos().to_string()
}

fn cache_dir(recipe: &Recipe) -> PathBuf {
    let made_by = match recipe.release {
        Release::Current => String::new(),
        Release::Previous => Vanilla::locate_previous(Path::new(MANIFEST_DIR)).version,
    };
    let text = format!("{}{}{:?}{made_by}", recipe.kind, recipe.forced, recipe.full);
    let key = text.bytes().fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME));
    shelf().join(WORLDS).join(format!("{}-{key:016x}", recipe.name))
}

fn cached(recipe: &Recipe) -> PathBuf {
    let _generating = GENERATING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let dir = cache_dir(recipe);
    fs::create_dir_all(dir.parent().expect("a cache sits in the worlds folder")).expect("the worlds folder can be created");
    let _locked = CacheLock::take(&dir);
    if !dir.join(COMPLETE_MARKER).is_file() {
        generate(recipe, &dir);
    }
    dir
}

fn generate(recipe: &Recipe, dir: &Path) {
    let Recipe { release, kind, forced, full, time, settle, .. } = recipe;
    let world = dir.join("world");
    if dir.exists() {
        fs::remove_dir_all(dir).expect("old world cache can be removed");
    }
    fs::create_dir_all(dir).expect("world cache can be created");
    fs::write(
        dir.join("server.properties"),
        format!("{GENERATION_PROPERTIES}{kind}server-port={}\n", free_port()),
    )
    .expect("writable");
    fs::write(dir.join("eula.txt"), "eula=true\n").expect("writable");
    let mut server = match release {
        Release::Current => vanilla_server(MANIFEST_DIR, dir, &["nogui"]),
        Release::Previous => previous_vanilla_server(MANIFEST_DIR, dir, &["nogui"]),
    };
    let mut vanilla = server
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("vanilla starts");
    let stdout = vanilla.stdout.take().expect("stdout is piped");
    let (lines, received) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                return;
            }
        }
    });
    loop {
        let line = received
            .recv_timeout(STARTUP_LIMIT)
            .expect("vanilla finishes starting");
        if line.contains("Done (") {
            break;
        }
    }
    let mut stdin = vanilla.stdin.take().expect("stdin is piped");
    stdin
        .write_all(format!("{SETUP_COMMANDS}{forced}").as_bytes())
        .expect("vanilla reads commands");
    thread::sleep(*time);
    stdin
        .write_all(FINISH_COMMANDS.as_bytes())
        .expect("vanilla reads commands");
    drop(stdin);
    let status = vanilla.wait().expect("vanilla stops");
    assert!(status.success(), "vanilla stopped with {status}");
    check_full(&world, full);
    settle(&world);
    fs::write(dir.join(COMPLETE_MARKER), generation_id()).expect("writable");
}

fn check_full(world: &Path, full: &Full) {
    let (xs, zs) = match full {
        Full::Square(range) => (range.clone(), range.clone()),
        Full::AroundSpawn(radius) => {
            let radius = *radius;
            let spawn = LevelData::load(world).expect("vanilla wrote level.dat").spawn;
            let (x, z) = (spawn.x >> 4, spawn.z >> 4);
            (x - radius..=x + radius, z - radius..=z + radius)
        }
    };
    check_chunks(world, OVERWORLD_REGIONS, xs, zs);
}

fn check_square(world: &Path, regions: &str, range: RangeInclusive<i32>) {
    check_chunks(world, regions, range.clone(), range);
}

fn check_chunks(world: &Path, regions: &str, xs: RangeInclusive<i32>, zs: RangeInclusive<i32>) {
    let mut storage = ChunkStorage::new(world.join(regions));
    for x in xs {
        for z in zs.clone() {
            let chunk = storage
                .read(x, z)
                .unwrap_or_else(|error| panic!("chunk {x},{z} can't be read: {error}"))
                .unwrap_or_else(|| panic!("vanilla did not save chunk {x},{z}"));
            assert_eq!(
                chunk.string("status").or_else(|| chunk.string("Status")),
                Some("minecraft:full"),
                "chunk {x},{z} is not fully generated; raise GENERATION_TIME"
            );
        }
    }
}

pub fn copy_world(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("world copy can be created");
    for entry in fs::read_dir(from).expect("world folder is readable") {
        let entry = entry.expect("world entries are readable");
        let target = to.join(entry.file_name());
        let kind = entry.file_type().expect("file type is readable");
        if kind.is_symlink() {
            let linked = fs::read_link(entry.path()).expect("world links are readable");
            std::os::unix::fs::symlink(linked, target).expect("world links can be copied");
        } else if kind.is_dir() {
            copy_world(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("world files can be copied");
        }
    }
}
