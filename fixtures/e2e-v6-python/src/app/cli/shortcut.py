from app.lib.internal import secret


def peek() -> int:
    return secret()
