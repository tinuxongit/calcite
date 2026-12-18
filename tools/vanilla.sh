#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
config="$root/vanilla.toml"
cache="$root/.vanilla"

config_value() {
  local key
  key="$1"
  local value
  value=$(sed -n "s/^$key = \"\(.*\)\"\$/\1/p" "$config")
  if [[ -z "$value" ]]; then
    echo "vanilla.toml: missing $key" >&2
    exit 1
  fi
  printf '%s\n' "$value"
}

download() {
  local url
  url="$1"
  local dest
  dest="$2"
  local algorithm
  algorithm="$3"
  local expected
  expected="$4"
  if [[ -f "$dest" ]]; then
    return
  fi
  echo "Downloading $url"
  curl -fsSL "$url" -o "$dest.part"
  # macOS ships BSD checksum tools without --check --quiet, so compare the digest itself.
  local actual
  if [[ $(uname -s) == Darwin ]]; then
    actual=$(shasum -a "${algorithm#sha}" "$dest.part" | cut -d' ' -f1)
  else
    actual=$("${algorithm}sum" "$dest.part" | cut -d' ' -f1)
  fi
  if [[ $actual != "$expected" ]]; then
    echo "$dest.part: $algorithm is $actual, expected $expected" >&2
    exit 1
  fi
  mv "$dest.part" "$dest"
}

version=$(config_value version)
vineflower_version=$(config_value vineflower_version)
vineflower_sha256=$(config_value vineflower_sha256)

out="$cache/$version"
mkdir -p "$out"

# The JDK archive keeps the JDK one directory down, or in jdk/Contents/Home on macOS.
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) jdk_os=windows; jdk_archive=zip; exe=.exe; separator=";"; jdk_depth=1 ;;
  Darwin) jdk_os=mac; jdk_archive=tar.gz; exe=""; separator=":"; jdk_depth=3 ;;
  *) jdk_os=linux; jdk_archive=tar.gz; exe=""; separator=":"; jdk_depth=1 ;;
esac
case "$(uname -m)" in
  arm64 | aarch64) jdk_arch=aarch64 ;;
  *) jdk_arch=x64 ;;
esac
if [[ $jdk_os == linux ]]; then jdk_arch=x64; fi
cores=$(nproc 2> /dev/null || sysctl -n hw.ncpu)

native() {
  if [[ $jdk_os == windows ]]; then cygpath -w "$1"; else printf '%s
' "$1"; fi
}

manifest=$(curl -fsSL https://piston-meta.mojang.com/mc/game/version_manifest_v2.json)
version_url=$(jq -er --arg v "$version" '.versions[] | select(.id == $v) | .url' <<<"$manifest")
version_json=$(curl -fsSL "$version_url")
server_url=$(jq -er '.downloads.server.url' <<<"$version_json")
server_sha1=$(jq -er '.downloads.server.sha1' <<<"$version_json")
java_major=$(jq -er '.javaVersion.majorVersion' <<<"$version_json")
pinned_sha1=$(config_value server_sha1)
if [[ "$server_sha1" != "$pinned_sha1" ]]; then
  echo "vanilla.toml: server_sha1 is $pinned_sha1 but Mojang lists $server_sha1 for $version" >&2
  exit 1
fi

download "$server_url" "$out/server.jar" sha1 "$server_sha1"

jdk="$cache/jdk-$java_major"
if [[ ! -x "$jdk/bin/java$exe" ]]; then
  jdk_assets=$(curl -fsSL "https://api.adoptium.net/v3/assets/latest/$java_major/hotspot?architecture=$jdk_arch&image_type=jdk&os=$jdk_os&vendor=eclipse")
  jdk_url=$(jq -er '.[0].binary.package.link' <<<"$jdk_assets")
  jdk_sha256=$(jq -er '.[0].binary.package.checksum' <<<"$jdk_assets")
  download "$jdk_url" "$jdk.$jdk_archive" sha256 "$jdk_sha256"
  rm -rf "$jdk.part"
  mkdir -p "$jdk.part"
  if [[ $jdk_archive == zip ]]; then
    unzip -q "$jdk.$jdk_archive" -d "$jdk.part"
    mv "$jdk.part"/*/ "$jdk"
    rm -rf "$jdk.part"
  else
    tar -xzf "$jdk.$jdk_archive" -C "$jdk.part" --strip-components="$jdk_depth"
    mv "$jdk.part" "$jdk"
  fi
  rm "$jdk.$jdk_archive"
fi
java="$jdk/bin/java$exe"

vineflower="$cache/vineflower-$vineflower_version.jar"
download "https://repo1.maven.org/maven2/org/vineflower/vineflower/$vineflower_version/vineflower-$vineflower_version.jar" "$vineflower" sha256 "$vineflower_sha256"

bundle="$out/bundle"
if [[ ! -d "$bundle" ]]; then
  rm -rf "$bundle.part"
  entries=()
  while IFS= read -r entry; do entries+=("$entry"); done < <(unzip -Z1 "$out/server.jar" | grep -E '^META-INF/(versions|libraries)/.*[^/]$')
  unzip -q "$out/server.jar" "${entries[@]}" -d "$bundle.part"
  mv "$bundle.part" "$bundle"
fi
server_jar=$(native "$bundle/META-INF/versions/$version/server-$version.jar")
libraries=()
while IFS= read -r library; do libraries+=("$(native "$library")"); done < <(find "$bundle/META-INF/libraries" -name '*.jar' | sort)

if [[ ! -d "$out/generated" ]]; then
  echo "Running the vanilla data generator"
  rm -rf "$out/generated.part" "$out/datagen"
  mkdir -p "$out/datagen"
  classpath=$(IFS=$separator; echo "$server_jar$separator${libraries[*]}")
  (cd "$out/datagen" && "$java" -cp "$classpath" net.minecraft.data.Main --all --output "$(native "$out/generated.part")")
  mv "$out/generated.part" "$out/generated"
  rm -rf "$out/datagen"
fi

externals=()
for library in "${libraries[@]}"; do
  externals+=("--add-external=$library")
done

if [[ ! -d "$out/src" ]]; then
  echo "Decompiling server-$version.jar"
  rm -rf "$out/src.part"
  "$java" -Xmx6g -jar "$(native "$vineflower")" --log-level=warn --thread-count="$cores" "${externals[@]}" "$server_jar" "$(native "$out/src.part")"
  mv "$out/src.part" "$out/src"
fi

for path in com/mojang/authlib com/mojang/brigadier com/mojang/datafixerupper com/mojang/logging org/apache/logging/log4j/log4j-core; do
  name=${path##*/}
  if [[ ! -d "$out/libs/$name" ]]; then
    echo "Decompiling $name"
    library=$(native "$(find "$bundle/META-INF/libraries/$path" -name '*.jar' | head -1)")
    rm -rf "$out/libs/$name.part"
    mkdir -p "$out/libs/$name.part"
    "$java" -Xmx2g -jar "$(native "$vineflower")" --log-level=warn "${externals[@]}" "$library" "$(native "$out/libs/$name.part")"
    mv "$out/libs/$name.part" "$out/libs/$name"
  fi
done

echo "Vanilla $version ready in $out"
