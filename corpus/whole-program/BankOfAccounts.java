import java.util.*;

/** A bank: accounts found by their numbers, transfers that fail, and totals of the owners. */
public class BankOfAccounts {
    enum Kind { CHECKING, SAVINGS }

    static class InsufficientFundsException extends Exception {
        private final long missing;

        InsufficientFundsException(String account, long missing) {
            super("Account " + account + " is short of " + missing);
            this.missing = missing;
        }

        long getMissing() {
            return missing;
        }
    }

    static class Transaction {
        final String type;
        final long amount;
        final long balanceAfter;

        Transaction(String type, long amount, long balanceAfter) {
            this.type = type;
            this.amount = amount;
            this.balanceAfter = balanceAfter;
        }

        @Override
        public String toString() {
            return String.format("%-10s %8d -> %8d", type, amount, balanceAfter);
        }
    }

    static class Account {
        private final String id;
        private final String owner;
        private final Kind kind;
        private long balance;
        private final List<Transaction> history = new ArrayList<>();

        Account(String id, String owner, Kind kind) {
            this.id = id;
            this.owner = owner;
            this.kind = kind;
        }

        String getId() {
            return id;
        }

        String getOwner() {
            return owner;
        }

        Kind getKind() {
            return kind;
        }

        long getBalance() {
            return balance;
        }

        List<Transaction> getHistory() {
            return history;
        }

        void deposit(long amount) {
            if (amount <= 0) {
                throw new IllegalArgumentException("Deposit must be positive: " + amount);
            }
            balance += amount;
            history.add(new Transaction("deposit", amount, balance));
        }

        void withdraw(long amount) throws InsufficientFundsException {
            if (amount > balance) {
                throw new InsufficientFundsException(id, amount - balance);
            }
            balance -= amount;
            history.add(new Transaction("withdraw", amount, balance));
        }

        void addInterest(double rate) {
            long interest = Math.round(balance * rate);
            if (interest > 0) {
                balance += interest;
                history.add(new Transaction("interest", interest, balance));
            }
        }
    }

    private final Map<String, Account> accounts = new LinkedHashMap<>();
    private int nextNumber = 1;
    private int failures;

    Account open(String owner, Kind kind, long initial) {
        String id = (kind == Kind.CHECKING ? "C" : "S") + String.format("%03d", nextNumber++);
        Account account = new Account(id, owner, kind);
        if (initial > 0) {
            account.deposit(initial);
        }
        accounts.put(id, account);
        return account;
    }

    Account find(String id) {
        Account account = accounts.get(id);
        if (account == null) {
            throw new NoSuchElementException("No account " + id);
        }
        return account;
    }

    boolean transfer(String from, String to, long amount) {
        try {
            Account source = find(from);
            Account target = find(to);
            source.withdraw(amount);
            target.deposit(amount);
            return true;
        } catch (InsufficientFundsException e) {
            failures++;
            System.out.println("Transfer failed: " + e.getMessage() + " (" + e.getMissing() + ")");
            return false;
        } catch (NoSuchElementException e) {
            failures++;
            System.out.println("Transfer failed: " + e.getMessage());
            return false;
        }
    }

    void endOfMonth(double rate) {
        for (Account account : accounts.values()) {
            if (account.getKind() == Kind.SAVINGS) {
                account.addInterest(rate);
            }
        }
    }

    Map<String, Long> totalsByOwner() {
        Map<String, Long> totals = new TreeMap<>();
        for (Account account : accounts.values()) {
            totals.merge(account.getOwner(), account.getBalance(), Long::sum);
        }
        return totals;
    }

    Optional<Account> richest() {
        return accounts.values().stream().max(Comparator.comparingLong(Account::getBalance));
    }

    public static void main(String[] args) {
        BankOfAccounts bank = new BankOfAccounts();
        String anna = bank.open("Anna", Kind.CHECKING, 1_000).getId();
        String annaSavings = bank.open("Anna", Kind.SAVINGS, 25_000).getId();
        String ben = bank.open("Ben", Kind.CHECKING, 0).getId();
        String cleo = bank.open("Cleo", Kind.SAVINGS, 7_777).getId();
        bank.transfer(anna, ben, 300);
        bank.transfer(ben, cleo, 450);
        bank.transfer(annaSavings, anna, 5_000);
        bank.transfer(anna, "X999", 1);
        bank.endOfMonth(0.0125);
        try {
            bank.find(ben).deposit(-5);
        } catch (IllegalArgumentException e) {
            System.out.println("Rejected: " + e.getMessage());
        }
        for (Map.Entry<String, Long> entry : bank.totalsByOwner().entrySet()) {
            System.out.println(entry.getKey() + ": " + entry.getValue());
        }
        bank.richest().ifPresent(a -> System.out.println("Richest: " + a.getOwner() + " " + a.getId()));
        for (Transaction t : bank.find(anna).getHistory()) {
            System.out.println(t);
        }
        System.out.println("Failures: " + bank.failures);
    }
}
