#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VENV_DIR="$ROOT_DIR/.venv"

# Linux/macOS usually expose python3. Windows Git Bash often only has python.
if [ -z "${PYTHON_BIN:-}" ]; then
  if command -v python3 >/dev/null 2>&1; then
    PYTHON_BIN="python3"
  elif command -v python >/dev/null 2>&1; then
    PYTHON_BIN="python"
  else
    echo "Python 3 is required but was not found on PATH." >&2
    exit 1
  fi
elif ! command -v "$PYTHON_BIN" >/dev/null 2>&1; then
  echo "Python 3 is required but '$PYTHON_BIN' was not found on PATH." >&2
  exit 1
fi

if [ ! -d "$VENV_DIR" ]; then
  "$PYTHON_BIN" -m venv "$VENV_DIR"
fi

# Unix venvs install bin/python. Windows venvs install Scripts/python.exe.
if [ -x "$VENV_DIR/bin/python" ]; then
  VENV_PYTHON="$VENV_DIR/bin/python"
elif [ -f "$VENV_DIR/Scripts/python.exe" ]; then
  VENV_PYTHON="$VENV_DIR/Scripts/python.exe"
else
  echo "Could not find the virtual environment Python in $VENV_DIR." >&2
  echo "Remove that folder and run this script again." >&2
  exit 1
fi

if ! "$VENV_PYTHON" - <<'PY' >/dev/null 2>&1
import streamlit  # noqa: F401
import yt_dlp  # noqa: F401
PY
then
  "$VENV_PYTHON" -m ensurepip --upgrade >/dev/null
  "$VENV_PYTHON" -m pip install --upgrade pip >/dev/null
  "$VENV_PYTHON" -m pip install -r "$ROOT_DIR/requirements.txt"
fi

exec "$VENV_PYTHON" -m streamlit run "$ROOT_DIR/app.py"
