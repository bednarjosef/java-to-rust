import java.util.function.Supplier;

/** Classes within a class, made for an object that is not the one at work. */
public class PartsOfOthers {
    static class Shop {
        private final String name;
        private int sold;

        Shop(String name) {
            this.name = name;
        }

        class Rule {
            boolean lets(String item) {
                return item.length() < name.length();
            }

            String shop() {
                return name;
            }
        }

        int sell(String item, Rule rule) {
            if (rule.lets(item)) {
                sold++;
            }
            return sold;
        }
    }

    static class Buyer {
        private final Shop shop;
        private int asked;

        Buyer(Shop shop) {
            this.shop = shop;
        }

        class Mark {
            final int of;

            Mark(int of) {
                this.of = of;
                asked++;
            }

            boolean same(Mark other) {
                return of == other.of;
            }
        }

        <T> T run(Supplier<T> given) {
            return given.get();
        }

        <T> int buy(T item) {
            Mark mark = new Mark(item.hashCode());
            return run(() -> shop.sell(item.toString(), shop.new Rule() {
                @Override
                boolean lets(String text) {
                    return super.lets(text) && !new Mark(text.length()).same(mark);
                }
            }));
        }

        int plain(String item) {
            return shop.sell(item, shop.new Rule());
        }
    }

    public static void main(String[] args) {
        Shop shop = new Shop("Corner");
        Buyer buyer = new Buyer(shop);
        System.out.println(buyer.buy("tea"));
        System.out.println(buyer.buy(12));
        System.out.println(buyer.buy("chocolate"));
        System.out.println(buyer.buy(1) + " " + buyer.plain("milk") + " " + buyer.asked);
        System.out.println(shop.new Rule().shop());
        Buyer second = new Buyer(new Shop("Market place"));
        System.out.println(second.buy("chocolate") + " " + second.asked + " " + buyer.asked + " " + second.shop.name);
    }
}
