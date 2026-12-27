import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Accounts that know their owner and their branch, each of which knows its accounts: a method that
 * needs the people alone has a name that is that of a local elsewhere, too. An owner can be without a
 * name, which many lines print.
 */
public class OnePartOfTheWhole {
    static final class Person {
        String name;
        final List<Account> accounts = new ArrayList<>();
        int age;

        Person(String name, int age) {
            this.name = name;
            this.age = age;
        }
    }

    static final class Branch {
        final String town;
        final List<Account> accounts = new ArrayList<>();

        Branch(String town) {
            this.town = town;
        }
    }

    static final class Account {
        final Person owner;
        final Branch branch;
        int cents;
        Account savings;

        Account(Person owner, Branch branch, int cents) {
            this.owner = owner;
            this.branch = branch;
            this.cents = cents;
            owner.accounts.add(this);
            branch.accounts.add(this);
        }

        boolean adult() {
            return owner.age >= 18;
        }

        int age() {
            return owner.age;
        }

        int behind() {
            return savings == null ? 0 : savings.cents;
        }

        void pay(int amount) {
            if (cents < amount && savings != null) {
                int missing = Math.min(amount - cents, savings.cents);
                savings.cents -= missing;
                cents += missing;
            }
            cents -= amount;
        }
    }

    static String kind(Account account) {
        boolean adult = account.adult();
        int age = account.age();
        return adult ? "full" : age > 12 ? "young" : "child";
    }

    static void greet(Person p) {
        System.out.println("Dear " + p.name + ",");
    }

    static void remind(Person p) {
        System.out.println("A reminder for " + p.name);
    }

    static void part(Person p) {
        System.out.println("Goodbye, " + p.name + "!");
    }

    static void report(Branch branch) {
        Map<String, Integer> byKind = new HashMap<>();
        int behind = 0;
        for (Account a : branch.accounts) {
            byKind.merge(kind(a), a.cents, Integer::sum);
            behind += a.behind();
        }
        System.out.println(branch.town + ": full " + byKind.getOrDefault("full", 0) + ", young "
                + byKind.getOrDefault("young", 0) + ", child " + byKind.getOrDefault("child", 0) + ", behind " + behind);
    }

    public static void main(String[] args) {
        Branch north = new Branch("North");
        Branch south = new Branch("South");
        Person ada = new Person("Ada", 36);
        Person someone = new Person(null, 15);
        Person kim = new Person("Kim", 9);
        Account first = new Account(ada, north, 500);
        first.savings = new Account(ada, south, 2_000);
        Account second = new Account(someone, north, 120);
        Account third = new Account(kim, south, 45);
        for (int month = 1; month <= 6; month++) {
            first.pay(150 * month);
            second.pay(10);
            third.pay(month);
            if (month % 3 == 0) {
                report(north);
                report(south);
            }
        }
        for (Person p : List.of(ada, someone, kim)) {
            greet(p);
            int total = 0;
            for (Account a : p.accounts) {
                total += a.cents;
            }
            if (total < 100) {
                remind(p);
            }
            part(p);
        }
        kim.age += 10;
        someone.name = "Sam";
        greet(someone);
        System.out.println(kind(third) + " " + kind(second));
    }
}
