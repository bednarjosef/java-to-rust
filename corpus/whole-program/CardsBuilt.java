import java.util.ArrayList;
import java.util.List;

// Objects with many parts are made by builders: by a chain of calls, by one that starts from what
// another object has, and by one that goes on from call to call and stays a builder.
public class CardsBuilt {
    enum Rarity {
        COMMON,
        RARE,
        LEGENDARY
    }

    static final class Card {
        final String name;
        final Rarity rarity;
        final int cost;
        final int hitPoints;
        final int damage;
        final int range;
        final boolean flies;
        final List<String> tags;

        private Card(Builder b) {
            name = b.name;
            rarity = b.rarity;
            cost = b.cost;
            hitPoints = b.hitPoints;
            damage = b.damage;
            range = b.range;
            flies = b.flies;
            tags = b.tags;
        }

        static Builder builder() {
            return new Builder();
        }

        String line() {
            String more = flies ? ", flies" : "";
            return name + " (" + rarity + ", " + cost + "): " + hitPoints + " hp, " + damage + " damage at " + range
                    + more + " " + tags;
        }

        static final class Builder {
            private String name = "?";
            private Rarity rarity = Rarity.COMMON;
            private int cost;
            private int hitPoints;
            private int damage;
            private int range = 1200;
            private boolean flies;
            private List<String> tags = List.of();

            Builder name(String name) {
                this.name = name;
                return this;
            }

            Builder rarity(Rarity rarity) {
                this.rarity = rarity;
                return this;
            }

            Builder cost(int cost) {
                this.cost = cost;
                return this;
            }

            Builder hitPoints(int hitPoints) {
                this.hitPoints = hitPoints;
                return this;
            }

            Builder damage(int damage) {
                this.damage = damage;
                return this;
            }

            Builder range(int range) {
                this.range = range;
                return this;
            }

            Builder flies(boolean flies) {
                this.flies = flies;
                return this;
            }

            Builder tags(List<String> tags) {
                this.tags = tags;
                return this;
            }

            Card build() {
                return new Card(this);
            }
        }
    }

    record Spell(String name, int cost, int radius, int damage, double push) {
        static SpellBuilder builder() {
            return new SpellBuilder();
        }

        SpellBuilder toBuilder() {
            return new SpellBuilder().name(name).cost(cost).radius(radius).damage(damage).push(push);
        }
    }

    static class SpellBuilder {
        private String name;
        private int cost;
        private boolean radiusSet;
        private int radiusValue;
        private int damage;
        private double push;

        SpellBuilder name(String name) {
            this.name = name;
            return this;
        }

        SpellBuilder cost(int cost) {
            this.cost = cost;
            return this;
        }

        SpellBuilder radius(int radius) {
            this.radiusValue = radius;
            this.radiusSet = true;
            return this;
        }

        SpellBuilder damage(int damage) {
            this.damage = damage;
            return this;
        }

        SpellBuilder push(double push) {
            this.push = push;
            return this;
        }

        Spell build() {
            int radius = this.radiusValue;
            if (!this.radiusSet) {
                radius = usualRadius();
            }
            return new Spell(name, cost, radius, damage, push);
        }

        private static int usualRadius() {
            return 2500;
        }
    }

    static final class Report {
        private final StringBuilder text = new StringBuilder();
        private int lines;

        Report line(String line) {
            lines++;
            text.append(lines).append(". ").append(line).append('\n');
            return this;
        }

        String build() {
            return text.toString();
        }
    }

    static final Spell ZAP = Spell.builder().name("Zap").cost(2).damage(159).build();

    static int asked;

    static int next(int step) {
        asked += step;
        return asked;
    }

    static Card scaled(Card card, int percent) {
        return Card.builder()
                .name(card.name + " at " + percent + "%")
                .rarity(card.rarity)
                .cost(card.cost)
                .hitPoints(card.hitPoints * percent / 100)
                .damage(card.damage * percent / 100)
                .range(card.range)
                .tags(card.tags)
                .build();
    }

    static Card read(String row) {
        String[] parts = row.split(",");
        Card.Builder b = Card.builder().name(parts[0]);
        if (parts.length > 1) {
            b.cost(Integer.parseInt(parts[1]));
        }
        if (parts.length > 2) {
            b.hitPoints(Integer.parseInt(parts[2])).flies(true);
        }
        return b.build();
    }

    public static void main(String[] args) {
        List<Card> cards = new ArrayList<>();
        cards.add(Card.builder().name("Knight").cost(3).hitPoints(1766).damage(202).tags(List.of("ground")).build());
        cards.add(
                Card.builder()
                        .name("Princess")
                        .rarity(Rarity.LEGENDARY)
                        .range(9000)
                        .damage(next(100))
                        .cost(next(3))
                        .build());
        cards.add(scaled(cards.get(0), 110));
        cards.add(read("Bat,1,81"));
        cards.add(read("Mirror"));
        for (Card card : cards) {
            System.out.println(card.line());
        }
        Spell big = ZAP.toBuilder().name("Big " + ZAP.name()).radius(4000).build();
        System.out.println(ZAP);
        System.out.println(big);
        System.out.println(Spell.builder().name("Log").push(1.5).radius(next(7)).build());
        System.out.print(new Report().line("made " + cards.size()).line("asked " + asked).build());
    }
}
