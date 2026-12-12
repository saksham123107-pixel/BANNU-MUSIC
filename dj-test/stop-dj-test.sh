#!/bin/sh
# Stops the JustMusic AI DJ test stack. Data and downloaded models are kept (named volumes).
cd "$(dirname "$0")"
docker compose down
