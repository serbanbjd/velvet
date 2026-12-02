# The website is pre-rendered to static HTML at build time (no WASM), then
# served by nginx. See velvet-site/src/main.rs.

# ── Build stage ──────────────────────────────────────────────────────────────
FROM rust:1.85-bookworm AS builder

# Node.js 22 for the Tailwind CSS v4 CLI
RUN curl -fsSL https://deb.nodesource.com/setup_22.x | bash - \
    && apt-get install -y nodejs \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Install npm deps first (cached as long as package-lock.json doesn't change)
COPY velvet-site/package.json velvet-site/package-lock.json velvet-site/
RUN cd velvet-site && npm ci

COPY . .

# Rebuild the stylesheet from the current sources, then render the page.
RUN cd velvet-site \
    && ./node_modules/.bin/tailwindcss -i tailwind.css -o assets/tailwind.css --minify
RUN cargo run --locked --release -p velvet-site -- /app/public

# ── Serve stage ───────────────────────────────────────────────────────────────
FROM nginx:alpine

COPY --from=builder /app/public /usr/share/nginx/html
COPY nginx.conf /etc/nginx/templates/default.conf.template

EXPOSE 8080
