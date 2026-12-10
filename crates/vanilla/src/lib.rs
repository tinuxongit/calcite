use std::fs;
use std::path::{Path, PathBuf};

pub struct Vanilla {
    pub version: String,
    pub server_url: String,
    pub server_sha1: String,
    pub game_sha256: String,
    dir: PathBuf,
    cache: PathBuf,
}

const PREVIOUS: &str = "previous_";

impl Vanilla {
    pub fn locate(start: &Path) -> Vanilla {
        Vanilla::release(start, "", "run tools/vanilla.sh")
    }

    pub fn locate_previous(start: &Path) -> Vanilla {
        Vanilla::release(start, PREVIOUS, "run tools/vanilla.sh on that release's branch")
    }

    fn release(start: &Path, prefix: &str, remedy: &str) -> Vanilla {
        let root = start
            .ancestors()
            .find(|dir| dir.join("vanilla.toml").is_file())
            .unwrap_or_else(|| panic!("no vanilla.toml above {}", start.display()));
        let config_path = root.join("vanilla.toml");
        let config: toml::Table = fs::read_to_string(&config_path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", config_path.display()))
            .parse()
            .unwrap_or_else(|error| panic!("invalid {}: {error}", config_path.display()));
        let text = |key: &str| {
            let key = format!("{prefix}{key}");
            config
                .get(&key)
                .and_then(toml::Value::as_str)
                .unwrap_or_else(|| panic!("{} has no {key}", config_path.display()))
                .to_owned()
        };
        let version = text("version");
        let cache = root.join(".vanilla");
        let dir = cache.join(&version);
        assert!(
            dir.join("generated").is_dir() && dir.join("bundle").is_dir(),
            "vanilla {version} is missing in {}: {remedy}",
            dir.display()
        );
        Vanilla {
            version,
            server_url: text("server_url"),
            server_sha1: text("server_sha1"),
            game_sha256: text("game_sha256"),
            dir,
            cache,
        }
    }

    pub fn for_build_script(start: &Path) -> Vanilla {
        let vanilla = Vanilla::locate(start);
        println!("cargo::rerun-if-changed={}", vanilla.repository().join("vanilla.toml").display());
        println!("cargo::rerun-if-changed={}", vanilla.game_jar().display());
        vanilla
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn repository(&self) -> &Path {
        self.cache.parent().expect("the vanilla cache sits in the repository")
    }

    pub fn reports(&self) -> PathBuf {
        self.dir.join("generated/reports")
    }

    pub fn resources(&self) -> PathBuf {
        self.dir.join("src")
    }

    pub fn game_jar(&self) -> PathBuf {
        self.dir.join(format!("bundle/META-INF/versions/{0}/server-{0}.jar", self.version))
    }

    pub fn classpath(&self) -> Vec<PathBuf> {
        let bundle = self.dir.join("bundle/META-INF");
        let mut paths = vec![self.game_jar()];
        let mut libraries = Vec::new();
        collect_jars(&bundle.join("libraries"), &mut libraries);
        libraries.sort();
        paths.extend(libraries);
        paths
    }

    pub fn java(&self) -> PathBuf {
        fs::read_dir(&self.cache)
            .unwrap_or_else(|error| panic!("cannot list {}: {error}", self.cache.display()))
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("jdk-"))
            .map(|entry| entry.path().join("bin").join(format!("java{}", std::env::consts::EXE_SUFFIX)))
            .find(|java| java.is_file())
            .unwrap_or_else(|| panic!("no JDK in {}: run tools/vanilla.sh", self.cache.display()))
    }
}

fn collect_jars(dir: &Path, jars: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|error| panic!("cannot list {}: {error}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|error| panic!("cannot list {}: {error}", dir.display()))
            .path();
        if path.is_dir() {
            collect_jars(&path, jars);
        } else if path.extension().is_some_and(|extension| extension == "jar") {
            jars.push(path);
        }
    }
}
