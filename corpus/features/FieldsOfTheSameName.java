/** Fields that have the name of one that the superclass keeps to itself: an object has both. */
public class FieldsOfTheSameName {
    static class Account {
        int total;
        final String name;

        Account(String name) {
            this.name = name;
        }
    }

    static class Step {
        private final Account of;
        private int by;

        Step(Account of, int by) {
            this.of = of;
            this.by = by;
        }

        int apply() {
            of.total += by;
            by++;
            return of.total;
        }

        String text() {
            return of.name + " by " + by;
        }
    }

    /** A step on one account that another one is told of. */
    static class Told extends Step {
        private final Account of;
        private int by = 100;

        Told(Account of, Account other, int by) {
            super(other, by);
            this.of = of;
        }

        @Override
        String text() {
            by += 10;
            return of.name + " by " + by + ", " + super.text();
        }
    }

    /** One more below that. */
    static class Twice extends Told {
        private final String of = "twice";

        Twice(Account account, int by) {
            super(account, account, by);
        }

        @Override
        String text() {
            return of + " " + super.text();
        }
    }

    public static void main(String[] args) {
        Account first = new Account("first");
        Account second = new Account("second");
        Step[] steps = {new Step(first, 1), new Told(first, second, 2), new Twice(second, 3)};
        for (int round = 0; round < 2; round++) {
            for (Step step : steps) {
                System.out.println(step.text() + ": " + step.apply());
            }
        }
        System.out.println(first.total + " " + second.total);
    }
}
