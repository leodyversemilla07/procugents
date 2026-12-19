FROM node:24-bookworm-slim AS ui
WORKDIR /app
COPY backend/package*.json ./
RUN npm ci
COPY backend/ ./
RUN npm run types:check && npm run build

FROM rust:1.100-bookworm AS server
RUN apt-get update && apt-get install -y --no-install-recommends cmake pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY backend/ ./
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=server /app/target/release/procugents /usr/local/bin/procugents
COPY --from=ui /app/public public
COPY backend/resources/views resources/views
RUN mkdir -p storage/logs storage/app && chown -R 10001 storage && chmod -R a+rX public resources
USER 10001
ENV LISTEN_ADDR=0.0.0.0:8000
EXPOSE 8000
CMD ["sh","-c","procugents migrate --force && exec procugents"]
