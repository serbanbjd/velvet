# ── Build stage ──────────────────────────────────────────────────────────────
# Ubuntu 24.04 (GLIBC 2.39) required by the pre-built dioxus-cli binary
FROM ubuntu:24.04 AS builder

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y \
    build-essential \
    pkg-config \
    libssl-dev \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Node.js 22 (required by Tailwind CSS v4)
RUN curl -fsSL https://deb.nodesource.com/setup_22.x | bash - \
    && apt-get install -y nodejs \
    && rm -rf /var/lib/apt/lists/*

# Install Rust
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain 1.85.0
ENV PATH="/root/.cargo/bin:${PATH}"

# WASM compile target
RUN rustup target add wasm32-unknown-unknown

# cargo-binstall downloads pre-built binaries (avoids compiling dioxus-cli from source)
RUN curl -L --proto '=https' --tlsv1.2 -sSf \
    https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash
RUN cargo binstall dioxus-cli@0.7.9 --no-confirm

WORKDIR /app

# Copy manifests first so Cargo dependency layers are cached
COPY Cargo.toml Cargo.lock ./
COPY velvet/Cargo.toml velvet/Cargo.toml
COPY velvet-site/Cargo.toml velvet-site/Cargo.toml
COPY velvet-site/package.json velvet-site/package-lock.json velvet-site/

# Install npm deps (cached as long as package-lock.json doesn't change)
RUN cd velvet-site && npm ci

# Copy rest of source and build
COPY . .

WORKDIR /app/velvet-site
RUN dx bundle --web --release --debug-symbols=false

# ── Serve stage ───────────────────────────────────────────────────────────────
FROM nginx:alpine

COPY --from=builder /app/target/dx/velvet-site/release/web/public /usr/share/nginx/html
COPY nginx.conf /etc/nginx/templates/default.conf.template

EXPOSE 8080
