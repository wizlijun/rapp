# Build image for the headless Linux ARM64 package (scripts/package-linux-headless.sh).
# Ubuntu 20.04 is the glibc baseline (2.31, JetPack 5): what is built here also runs on 22.04.
FROM ubuntu:20.04
ARG RUST_VERSION
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
 && apt-get install -y --no-install-recommends build-essential pkg-config ca-certificates curl git file binutils \
 && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$RUST_VERSION" -c clippy \
 && rustc --version
