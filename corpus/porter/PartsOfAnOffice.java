import java.util.*;

public class PartsOfAnOffice {
    static class Company {
        final String name;
        final List<Team> teams = new ArrayList<>();
        int hired;

        Company(String name) { this.name = name; }

        Team open(String what) {
            Team t = new Team(this, what);
            teams.add(t);
            return t;
        }

        int wages() {
            int sum = 0;
            for (Team t : teams) sum += t.wages();
            return sum;
        }

        void report() {
            for (Team t : teams) System.out.println(t);
        }
    }

    static class Team {
        final Company company;
        final String what;
        final List<Person> people = new ArrayList<>();
        int bonus;

        Team(Company company, String what) {
            this.company = company;
            this.what = what;
        }

        void hire(String who, int wage) {
            people.add(new Person(this, who, wage));
            company.hired++;
        }

        void raise(int by) {
            bonus += by;
            for (Person p : people) p.raise(by);
        }

        int wages() {
            int sum = bonus;
            for (Person p : people) sum += p.wage;
            return sum;
        }

        @Override public String toString() {
            StringBuilder sb = new StringBuilder(company.name + "/" + what);
            for (Person p : people) sb.append(' ').append(p.badge());
            return sb.toString();
        }
    }

    static class Person {
        final Team team;
        final String who;
        int wage;

        Person(Team team, String who, int wage) {
            this.team = team;
            this.who = who;
            this.wage = wage;
        }

        void raise(int by) { wage += by * team.people.size(); }

        String badge() { return who + "@" + team.what + ":" + wage + "/" + team.bonus; }
    }

    public static void main(String[] args) {
        Company shop = new Company("shop");
        Team till = shop.open("till");
        till.hire("Ann", 20);
        till.hire("Bo", 18);
        Team stock = shop.open("stock");
        stock.hire("Cy", 15);
        till.raise(2);
        stock.raise(5);
        stock.hire("Di", 14);
        shop.report();
        System.out.println(shop.hired + " " + shop.wages());
        Company farm = new Company("farm");
        farm.open("barn").hire("Ed", 9);
        farm.report();
        System.out.println(farm.hired + " " + farm.wages());
    }
}
