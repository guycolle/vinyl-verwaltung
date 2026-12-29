# syntax=docker/dockerfile:1

FROM node:24-trixie-slim AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY frontend/ ./
# The commit, shown on the account page.
ARG REVISION=""
RUN REVISION="$REVISION" npm run build

FROM rust:1.100.1-slim-trixie AS backend
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# Describes the database for the SQL macros, because there is no database during the build.
COPY .sqlx/ .sqlx/
COPY backend/ backend/
COPY --from=frontend /src/frontend/dist frontend/dist
ENV SQLX_OFFLINE=true
# The cache mount is not part of the image layer, so the binary has to be copied out.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin vinyl-verwaltung \
    && cp target/release/vinyl-verwaltung /usr/local/bin/ \
    && mkdir /data

# Same Debian release as the build stage, so the C library matches. No shell, no package manager.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=backend /usr/local/bin/vinyl-verwaltung /usr/local/bin/vinyl-verwaltung
# 99:100 is nobody:users, the owner of appdata folders on Unraid.
COPY --from=backend --chown=99:100 /data /data
USER 99:100
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=6s --start-period=20s --retries=3 \
    CMD ["/usr/local/bin/vinyl-verwaltung", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/vinyl-verwaltung"]
