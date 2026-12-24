"""Accounts with a history, and what goes wrong with them."""
from dataclasses import dataclass, field


class BankError(Exception):
    pass


class InsufficientFunds(BankError):
    def __init__(self, needed: float, available: float):
        super().__init__(f"needs {needed:.2f} but has {available:.2f}")
        self.needed = needed
        self.available = available

    def missing(self) -> float:
        return self.needed - self.available


class UnknownAccount(BankError):
    pass


@dataclass
class Entry:
    kind: str
    amount: float


@dataclass
class Account:
    owner: str
    balance: float = 0.0
    history: list[Entry] = field(default_factory=list)

    def deposit(self, amount: float) -> None:
        if amount <= 0:
            raise ValueError("a deposit has to be more than nothing")
        self.balance += amount
        self.history.append(Entry("deposit", amount))

    def withdraw(self, amount: float) -> None:
        if amount > self.balance:
            raise InsufficientFunds(amount, self.balance)
        self.balance -= amount
        self.history.append(Entry("withdrawal", amount))


class Bank:
    def __init__(self) -> None:
        self.accounts: dict[str, Account] = {}
        self.failures = 0

    def open(self, owner: str, first: float) -> Account:
        account = Account(owner)
        account.deposit(first)
        self.accounts[owner] = account
        return account

    def find(self, owner: str) -> Account:
        if owner not in self.accounts:
            raise UnknownAccount(owner)
        return self.accounts[owner]

    def transfer(self, source: str, target: str, amount: float) -> bool:
        try:
            self.find(source).withdraw(amount)
            self.find(target).deposit(amount)
            return True
        except InsufficientFunds as e:
            print(f"  refused: {e} (short of {e.missing():.2f})")
        except BankError as e:
            print(f"  failed: {e}")
        finally:
            print(f"  {source} -> {target}: {amount}")
        self.failures += 1
        return False


def main() -> None:
    bank = Bank()
    bank.open("ada", 100.0)
    bank.open("grace", 20.5)
    print(bank.transfer("ada", "grace", 30.25))
    print(bank.transfer("grace", "ada", 500.0))
    print(bank.transfer("nobody", "ada", 1.0))
    try:
        bank.open("zero", 0.0)
    except ValueError as e:
        print("error:", e)
    for name, account in bank.accounts.items():
        print(name, account.balance, len(account.history))
        for entry in account.history:
            print("   ", entry)
    print(bank.accounts["ada"])
    print("failures:", bank.failures)
    total = sum(a.balance for a in bank.accounts.values())
    print(f"{total:.2f}")


if __name__ == "__main__":
    main()
