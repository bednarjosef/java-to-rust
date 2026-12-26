import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Builders that have a name for some statements, and objects that are another one but for a little. */
public class FilledInSteps {
    static final class Card {
        final String name;
        final int cost;
        final int count;
        final int level;
        final boolean flies;
        final List<String> tags;
        final String note;

        private Card(Builder b) {
            this.name = b.name;
            this.cost = b.cost;
            this.count = b.count;
            this.level = b.level;
            this.flies = b.flies;
            this.tags = new ArrayList<>(b.tags);
            this.note = b.note;
        }

        String shown() {
            return name + " " + cost + "x" + count + "@" + level + (flies ? " flies " : " ") + tags
                    + (note == null ? "" : " (" + note + ")");
        }

        static final class Builder {
            private final String name;
            private int cost = 1;
            private int count = 1;
            private int level = 9;
            private boolean flies;
            private final List<String> tags = new ArrayList<>();
            private String note;

            Builder(String name) {
                this.name = name;
            }

            Builder cost(int cost) {
                this.cost = cost;
                return this;
            }

            Builder count(int count) {
                this.count = count;
                return this;
            }

            Builder level(int level) {
                this.level = level;
                return this;
            }

            Builder flies(boolean flies) {
                this.flies = flies;
                return this;
            }

            Builder tag(String tag) {
                tags.add(tag);
                return this;
            }

            Builder note(String note) {
                this.note = note;
                return this;
            }

            Card build() {
                return new Card(this);
            }
        }
    }

    static Card card(String line) {
        String[] parts = line.split(" ");
        Card.Builder b = new Card.Builder(parts[0]);
        for (int i = 1; i < parts.length; i++) {
            String part = parts[i];
            if (part.startsWith("cost=")) {
                b.cost(Integer.parseInt(part.substring(5)));
            } else if (part.startsWith("count=")) {
                b.count(Integer.parseInt(part.substring(6)));
            } else if (part.startsWith("level=")) {
                b.level(Integer.parseInt(part.substring(6)));
            } else if (part.equals("flies")) {
                b.flies(true);
            } else {
                b.tag(part);
            }
        }
        if (parts.length == 1) {
            b.note("only a name");
        }
        return b.build();
    }

    /** What an ability does, with the columns that nothing reads. */
    record Ability(String name, int cast, int delay, boolean keeps, int cooldown, int charges, String buff,
            List<String> unread) {
        Ability with(List<String> unread) {
            return new Ability(name, cast, delay, keeps, cooldown, charges, buff, unread);
        }
    }

    static List<String> more(List<String> known, Map<String, Integer> row) {
        List<String> all = new ArrayList<>(known);
        for (String column : List.of("Sound", "Effect", "Icon")) {
            if (row.containsKey(column)) {
                all.add(column);
            }
        }
        return all;
    }

    static Ability ability(String name, Map<String, Integer> row) {
        List<String> unread = new ArrayList<>();
        if (row.getOrDefault("Morph", 0) > 0) {
            unread.add("Morph");
        }
        Ability ability = new Ability(name, row.getOrDefault("Cast", 0), row.getOrDefault("Delay", 100),
                row.containsKey("Keeps"), row.getOrDefault("Cooldown", 1000), row.getOrDefault("Charges", 1),
                row.containsKey("Buff") ? name + "Buff" : null, unread);
        return ability.with(more(ability.unread(), row));
    }

    public static void main(String[] args) {
        List<Card> cards = new ArrayList<>();
        for (String line : List.of("Knight cost=3 ground", "Bats cost=2 count=5 flies air swarm", "Rock",
                "Golem cost=8 level=11 ground tank")) {
            cards.add(card(line));
        }
        for (Card card : cards) {
            System.out.println(card.shown());
        }
        Map<String, Integer> row = new HashMap<>();
        row.put("Cast", 300);
        row.put("Morph", 1);
        row.put("Icon", 4);
        row.put("Buff", 7);
        System.out.println(ability("Dash", row));
        row.remove("Buff");
        row.put("Keeps", 1);
        System.out.println(ability("Hide", row));
    }
}
