import java.util.ArrayList;
import java.util.List;

/** Jobs of several kinds wait in a list; while one is done, others can join. */
public class JobsInAQueue {
    interface Job {}

    record Payment(int from, int to, int amount) implements Job {}

    record Letter(int to, String text, List<String> copies) implements Job {}

    record Fee(int account, int percent) implements Job {}

    record Closing(int account, int heir, String why) implements Job {}

    static class Bank {
        private final int[] balances = {500, 300, 0, 40};
        private final List<Job> jobs = new ArrayList<>();
        private final List<String> sent = new ArrayList<>();
        private final List<Closing> closed = new ArrayList<>();

        void add(Job job) {
            jobs.add(job);
        }

        void pay(int from, int to, int amount) {
            int paid = Math.min(amount, balances[from]);
            balances[from] -= paid;
            balances[to] += paid;
            if (paid < amount) {
                add(new Letter(from, "short of " + (amount - paid), List.of("the bank")));
            }
        }

        void send(Letter letter) {
            sent.add(letter.to() + ": " + letter.text());
            for (String copy : letter.copies()) {
                sent.add(copy + ": copy of " + letter.text() + " to " + letter.to());
            }
        }

        void close(Closing closing) {
            pay(closing.account(), closing.heir(), balances[closing.account()]);
            closed.add(closing);
            add(new Letter(closing.heir(), "you have it all", List.of()));
        }

        void work() {
            for (int i = 0; i < jobs.size(); i++) {
                Job job = jobs.get(i);
                if (job instanceof Payment payment) {
                    pay(payment.from(), payment.to(), payment.amount());
                    continue;
                }
                if (job instanceof Letter letter) {
                    send(letter);
                    continue;
                }
                if (job instanceof Fee fee) {
                    int due = balances[fee.account()] * fee.percent() / 100;
                    pay(fee.account(), 2, due);
                    continue;
                }
                close((Closing) job);
            }
            jobs.clear();
        }
    }

    public static void main(String[] args) {
        Bank bank = new Bank();
        bank.add(new Payment(0, 1, 120));
        bank.add(new Fee(1, 10));
        bank.add(new Payment(3, 0, 100));
        bank.add(new Closing(1, 3, "a fee too many"));
        bank.work();
        bank.add(new Fee(3, 50));
        bank.work();
        bank.send(new Letter(0, "happy new year", List.of("all", "none")));
        bank.close(new Closing(2, 1, "after " + bank.sent.size() + " letters"));
        for (Closing closing : bank.closed) {
            System.out.println(closing.account() + " went to " + closing.heir() + ": " + closing.why());
        }
        for (String line : bank.sent) {
            System.out.println(line);
        }
        for (int i = 0; i < bank.balances.length; i++) {
            System.out.println(i + " has " + bank.balances[i]);
        }
    }
}
