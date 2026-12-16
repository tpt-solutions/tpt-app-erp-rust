# The app as a static site. trunk builds it with the every-module config (tpt-app-erp.dev.toml,
# the same as `just serve-all`), and nginx serves it and forwards /api/ to erp-server, which is
# what the trunk dev proxy does locally.
#
# Built by docker-compose.yml; see the comments there.

# ---- Stage 1: build the site ---------------------------------------------
FROM rust:1-bookworm AS build

# Every domain module's feature, the same list as `just serve-all`.
ARG FEATURES=rates,wms,inv,oms,pos,tms,ar,ap,proc,mes,qms,cmms,crm,subs,fa,psa,fsm,con,re,rent,brew,scrap,aqua,marina,nurs

RUN rustup target add wasm32-unknown-unknown \
 && cargo install --locked trunk

WORKDIR /app
COPY . .
ENV TPT_APP_ERP_CONFIG=tpt-app-erp.dev.toml
RUN trunk build --release --features "${FEATURES}"

# ---- Stage 2: serve it ---------------------------------------------------
FROM nginx:1.27-alpine
COPY docker/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 80
