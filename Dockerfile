# ── Build stage ──────────────────────────────────────────────────────────────
FROM rust:1.85-slim AS builder

RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Node.js 22 (required by Tailwind CSS v4)
RUN curl -fsSL https://deb.nodesource.com/setup_22.x | bash - \
    && apt-get install -y nodejs \
    && rm -rf /var/lib/apt/lists/*

# WASM compile target + Dioxus CLI
RUN rustup target add wasm32-unknown-unknown
RUN cargo install dioxus-cli --locked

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
RUN dx bundle --web --release

# ── Serve stage ───────────────────────────────────────────────────────────────
FROM nginx:alpine

COPY --from=builder /app/velvet-site/dist /usr/share/nginx/html
COPY nginx.conf /etc/nginx/templates/default.conf.template

EXPOSE 8080
