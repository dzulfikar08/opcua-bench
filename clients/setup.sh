#!/usr/bin/env bash
# Installs the clients under test, pinned, into one directory (default tools/ in the repository): nothing global,
# no root. Re-running it skips what is already there. Every download is checked against its SHA-256/512.
#   clients/setup.sh [tools dir]
#
# Needs: Python 3 with venv, Node.js and npm, a C compiler, cmake, make, curl, tar. The Rust client and the
# simulator are built by cargo (see the README); Go, Java and Maven are downloaded here.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
tools=${1:-${TOOLS:-$here/../tools}}
mkdir -p "$tools/dl"
tools=$(cd "$tools" && pwd)
dl=$tools/dl

ASYNCUA=2.1.0                 # Python, FreeOpcUa (https://github.com/FreeOpcUa/opcua-asyncio)
NODE_OPCUA=2.160.0            # node-opcua-client; the version node-red-contrib-opcua 0.2.355 depends on
TELEGRAF=1.40.4               # inputs.opcua_listener, built on gopcua v0.9.1
TELEGRAF_SHA256=f7f255210961a6dc1601b3ef987c6547116d88a8d64438a5a0b644b8357d577b
GO=1.27.4                     # toolchain for clients/go (gopcua version: clients/go/go.mod)
GO_SHA256=7226736c2339719cda28fbf3a54d71aa63bcefe376e98cef00034268dab24840
OPEN62541=1.4.22              # C, https://github.com/open62541/open62541 (1.5.x refuses this simulator: see the README)
OPEN62541_SHA256=47ac337ec0312c2ad5a6879a3f960311ac48618504b7d67dc71ca6a8f4ae168a
JDK=21.0.13.1+2               # Eclipse Temurin, for Milo
JDK_SHA256=bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e
MAVEN=3.9.16                  # only to fetch Milo and its dependencies (clients/milo/pom.xml pins Milo)
MAVEN_SHA512=831a8591fe20c8243b1dbe7d71e3244f31d1665b0804b2e825e38cbbe5ce0cafb8338851f90780735568773e0a6cd07bbec107cda0b896b008b861075358b6f6

fetch() {  # fetch <url> <file> <sha256|sha512> <sum>
  if [[ ! -f $2 ]]; then curl -fsSL -o "$2.part" "$1" && mv "$2.part" "$2"; fi
  echo "$4  $2" | "${3}sum" -c --quiet
}

if [[ ! -x $tools/venv/bin/python ]] || ! "$tools/venv/bin/python" -c "import asyncua" 2>/dev/null; then
  python3 -m venv "$tools/venv"
  "$tools/venv/bin/pip" install --quiet --disable-pip-version-check "asyncua==$ASYNCUA"
fi

if [[ ! -d $tools/node/node_modules/node-opcua-client ]]; then
  mkdir -p "$tools/node"
  npm install --prefix "$tools/node" --no-audit --no-fund --silent "node-opcua-client@$NODE_OPCUA"
fi

if [[ ! -x $tools/telegraf/telegraf ]]; then
  mkdir -p "$tools/telegraf"
  tgz=$dl/telegraf-${TELEGRAF}_linux_amd64.tar.gz
  fetch "https://dl.influxdata.com/telegraf/releases/telegraf-${TELEGRAF}_linux_amd64.tar.gz" "$tgz" sha256 "$TELEGRAF_SHA256"
  tar xzf "$tgz" -C "$tools/telegraf" --strip-components=3 "telegraf-$TELEGRAF/usr/bin/telegraf"
fi

# Go and the gopcua client. Module and build caches stay in the tools directory.
if [[ ! -x $tools/go/bin/go ]]; then
  tgz=$dl/go$GO.linux-amd64.tar.gz
  fetch "https://go.dev/dl/go$GO.linux-amd64.tar.gz" "$tgz" sha256 "$GO_SHA256"
  tar xzf "$tgz" -C "$tools"
fi
export GOPATH=$tools/gopath GOCACHE=$tools/gocache GOTOOLCHAIN=local GOFLAGS=-mod=readonly
(cd "$here/go" && "$tools/go/bin/go" build -trimpath -o "$tools/bin/gopcua-client" .)

# open62541, built as one amalgamated source file and linked into clients/open62541/client.c.
if [[ ! -f $tools/open62541/build/open62541.c ]]; then
  tgz=$dl/open62541-$OPEN62541.tar.gz
  fetch "https://github.com/open62541/open62541/archive/refs/tags/v$OPEN62541.tar.gz" "$tgz" sha256 "$OPEN62541_SHA256"
  rm -rf "$tools/open62541" && mkdir -p "$tools/open62541"
  tar xzf "$tgz" -C "$tools/open62541" --strip-components=1
  cmake -S "$tools/open62541" -B "$tools/open62541/build" -DCMAKE_BUILD_TYPE=Release \
    -DUA_ENABLE_AMALGAMATION=ON -DUA_ENABLE_ENCRYPTION=OFF -DUA_ENABLE_SUBSCRIPTIONS=ON \
    -DUA_LOGLEVEL=300 -DUA_FORCE_WERROR=OFF -DUA_BUILD_EXAMPLES=OFF >/dev/null
  make -C "$tools/open62541/build" open62541-amalgamation-source open62541-amalgamation-header >/dev/null
fi
mkdir -p "$tools/bin"
cc -O2 -std=c99 -D_POSIX_C_SOURCE=200809L -I"$tools/open62541/build" -o "$tools/bin/open62541-client" \
  "$here/open62541/client.c" "$tools/open62541/build/open62541.c" -lm -lpthread

# Java and Milo. Maven runs once, without a daemon, to copy Milo and its dependencies into milo/lib.
if [[ ! -x $tools/jdk/bin/java ]]; then
  tgz=$dl/temurin-jdk-$JDK.tar.gz
  fetch "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-${JDK/+/%2B}/OpenJDK21U-jdk_x64_linux_hotspot_${JDK/+/_}.tar.gz" \
    "$tgz" sha256 "$JDK_SHA256"
  mkdir -p "$tools/jdk" && tar xzf "$tgz" -C "$tools/jdk" --strip-components=1
fi
if [[ ! -d $tools/milo/lib ]]; then
  if [[ ! -x $tools/maven/bin/mvn ]]; then
    tgz=$dl/apache-maven-$MAVEN-bin.tar.gz
    fetch "https://repo1.maven.org/maven2/org/apache/maven/apache-maven/$MAVEN/apache-maven-$MAVEN-bin.tar.gz" \
      "$tgz" sha512 "$MAVEN_SHA512"
    mkdir -p "$tools/maven" && tar xzf "$tgz" -C "$tools/maven" --strip-components=1
  fi
  JAVA_HOME=$tools/jdk "$tools/maven/bin/mvn" -B -q -f "$here/milo/pom.xml" -Dmaven.repo.local="$tools/m2" \
    dependency:copy-dependencies -DoutputDirectory="$tools/milo/lib" -DincludeScope=runtime
fi
mkdir -p "$tools/milo/classes"
"$tools/jdk/bin/javac" -nowarn -d "$tools/milo/classes" -cp "$tools/milo/lib/*" "$here/milo/MiloClient.java"

{
  echo "asyncua $("$tools/venv/bin/python" -c 'import importlib.metadata as m; print(m.version("asyncua"))') (Python $("$tools/venv/bin/python" -c 'import platform; print(platform.python_version())'))"
  echo "node-opcua-client $(node -p "require('$tools/node/node_modules/node-opcua-client/package.json').version") (Node.js $(node -v))"
  "$tools/telegraf/telegraf" --version
  echo "gopcua $(sed -n 's/.*github.com\/gopcua\/opcua \(v[0-9.]*\).*/\1/p' "$here/go/go.mod") ($("$tools/go/bin/go" version | cut -d' ' -f3))"
  echo "open62541 $OPEN62541 ($(cc --version | head -1), -O2, amalgamated, encryption off)"
  echo "milo $(ls "$tools/milo/lib" | sed -n 's/^milo-sdk-client-\(.*\)\.jar$/\1/p') ($("$tools/jdk/bin/java" -version 2>&1 | head -1))"
} > "$tools/versions.txt"
cat "$tools/versions.txt"
