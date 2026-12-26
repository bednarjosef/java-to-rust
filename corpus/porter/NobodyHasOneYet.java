import java.util.ArrayList;
import java.util.List;

/** Fields that have nothing until somebody sets them, in objects that are printed before that. */
public class NobodyHasOneYet {
    enum Rank {
        LOW, HIGH
    }

    static class Player {
        final String name;
        String title;
        Rank rank;
        Player rival;

        Player(String name) {
            this.name = name;
        }

        void promote(String title) {
            this.title = title;
            rank = Rank.HIGH;
        }

        @Override
        public String toString() {
            return name + " " + title + " " + rank + " " + (rival == null ? "alone" : rival.name);
        }
    }

    static class Team {
        private final List<Player> players = new ArrayList<>();
        private String motto;
        private String last;

        Player join(String name) {
            Player p = new Player(name);
            players.add(p);
            last = p.name;
            return p;
        }

        void show() {
            for (Player p : players) {
                System.out.println(p + ", " + p.title + ": " + motto);
            }
        }

        void choose(String motto) {
            this.motto = motto;
        }
    }

    /** Each has its text before anybody gets it. */
    static class Sign {
        String text;
        int size;

        @Override
        public String toString() {
            return text + "/" + size;
        }
    }

    static Sign sign(String text, int size) {
        Sign s = new Sign();
        s.text = text;
        if (size > 3) {
            s.size = size;
        }
        return s;
    }

    static class Form {
        private String user;
        private String city;
        private boolean sent;

        void setUser(String user) {
            this.user = user;
        }

        void setCity(String city) {
            this.city = city;
        }

        void send() {
            sent = true;
        }

        String text() {
            return user + " of " + city + (sent ? ", sent" : "");
        }
    }

    public static void main(String[] args) {
        Team t = new Team();
        System.out.println("last: " + t.last);
        t.join("ann");
        Player bob = t.join("bob");
        t.show();
        bob.promote("dr");
        bob.rival = t.players.get(0);
        t.choose("win");
        t.show();
        System.out.println("last: " + t.last);
        Form f = new Form();
        f.setUser("cy");
        System.out.println(f.text());
        f.setCity("rome");
        f.send();
        System.out.println(f.text());
        System.out.println(sign("exit", 2) + " " + sign("way in", 5));
    }
}
