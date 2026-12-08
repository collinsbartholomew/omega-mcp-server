FROM golang:1.27.3-alpine3.20 AS builder

WORKDIR /app

RUN apk add --no-cache git ca-certificates tzdata ffmpeg

COPY go.mod go.sum ./
RUN go mod download

COPY . .
RUN CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o /bin/media-mcp ./cmd/media-mcp
RUN CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o /bin/api ./cmd/api
RUN CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o /bin/worker ./cmd/worker
RUN CGO_ENABLED=0 go build -trimpath -ldflags="-s -w" -o /bin/auto-services ./cmd/auto-services

FROM alpine:3.20

RUN apk add --no-cache ca-certificates ffmpeg tzdata \
    && addgroup -g 1000 omega \
    && adduser -D -u 1000 -G omega omega

WORKDIR /app
RUN chown -R omega:omega /app

COPY --from=builder /bin/media-mcp /bin/media-mcp
COPY --from=builder /bin/api /bin/api
COPY --from=builder /bin/worker /bin/worker
COPY --from=builder /bin/auto-services /bin/auto-services

COPY --chown=omega:omega configs/ /app/configs/
COPY --chown=omega:omega migrations/ /app/migrations/

USER omega

EXPOSE 8080 8090

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD wget -qO- http://localhost:8080/health || exit 1

ENV SERVER_PORT=8080
ENV MCP_TRANSPORT=stdio
ENV DB_HOST=postgres
ENV DB_PORT=5432
ENV DB_USER=omega
ENV DB_NAME=omega_production
ENV DB_SSL_MODE=require
ENV STORAGE_ENDPOINT=minio:9000
ENV STORAGE_BUCKET=omega-assets
ENV STORAGE_USE_SSL=true
ENV NVIDIA_BASE_URL=https://ai.api.nvidia.com
ENV NVIDIA_MAX_RETRIES=3
ENV NVIDIA_TIMEOUT=120s
ENV JOB_WORKER_COUNT=4
ENV JOB_QUEUE_SIZE=100
ENV JOB_MAX_RETRIES=3
ENV JOB_RETRY_DELAY=5s
ENV JOB_TIMEOUT=3600s
ENV JOB_CONCURRENCY_LIMIT=10
ENV OMEGA_MODEL_FEED_PORT=8090

# NVIDIA_API_KEY / NVIDIA_API_KEY_1/2/3 must be provided at runtime
