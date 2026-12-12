from app.lib.internal import secret


def run(amount: int) -> bool:
    return amount > secret()
