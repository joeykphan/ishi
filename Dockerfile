# syntax=docker/dockerfile:1

ARG RUST_VERSION=1.96.1
ARG NODE_VERSION=26.14.0

FROM rust:${RUST_VERSION}-slim-trixie AS server
WORKDIR /src
RUN mkdir /data
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN target="$(rustc -vV | sed -n 's/^host: //p')" \
    && RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked --target "$target" -p ishi-server -p fake-teller \
    && install -D -t /out "target/$target/release/ishi-server" "target/$target/release/fake-teller"

FROM node:${NODE_VERSION}-trixie-slim AS web
WORKDIR /web
COPY web/package.json web/pnpm-lock.yaml ./
RUN npm install --global --no-fund --no-audit "$(node -p 'require("./package.json").packageManager')" \
    && pnpm install --frozen-lockfile
COPY web ./

FROM web AS web-prod
ARG VITE_TELLER_APP_ID=""
ARG VITE_TELLER_ENV="development"
RUN pnpm build

FROM web AS web-dev
ENV VITE_TELLER_CONNECT=fake \
    VITE_FAKE_TELLER_TOKEN=token_alex
RUN pnpm build

FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5 AS prod
COPY --from=server /out/ishi-server /usr/local/bin/ishi-server
COPY --from=web-prod /web/dist /srv/ishi/web
COPY --from=server --chown=65532:65532 /data /data
ENV BIND_ADDR=0.0.0.0:8080 \
    DATABASE_PATH=/data/ishi.db \
    WEB_DIST=/srv/ishi/web
VOLUME /data
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/ishi-server"]

FROM gcr.io/distroless/static-debian13:debug-nonroot@sha256:3e7f48d714a3298b4df1a69fbc8809dd6fadd16c306838862fffc2895b168158 AS dev
COPY --from=server /out/ishi-server /out/fake-teller /usr/local/bin/
COPY --from=web-dev /web/dist /srv/ishi/web
COPY --from=server --chown=65532:65532 /data /data
ENV BIND_ADDR=0.0.0.0:8080 \
    DATABASE_PATH=/data/ishi.db \
    WEB_DIST=/srv/ishi/web \
    TELLER_BASE_URL=http://127.0.0.1:8787
VOLUME /data
EXPOSE 8080
USER 65532:65532
HEALTHCHECK CMD ["wget", "-q", "-O", "/dev/null", "http://127.0.0.1:8080/"]
ENTRYPOINT ["sh", "-c", "fake-teller & exec ishi-server"]
