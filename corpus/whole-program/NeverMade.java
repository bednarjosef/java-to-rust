public class NeverMade {
    static class Item {
        final int n;

        Item(int n) {
            this.n = n;
        }
    }

    static class Env {
        final Env outer;
        final Item item;

        Env(Env outer, Item item) {
            this.outer = outer;
            this.item = item;
        }

        Env dup(Item item) {
            return new Env(this, item);
        }

        int depth() {
            return outer == null ? item.n : 1 + outer.depth();
        }
    }

    static class Gen {
        Env env;
        int made;

        int next() {
            made++;
            System.out.println("made " + made);
            return made;
        }

        int block(int n) {
            Env local = env.dup(new Item(next() + n));
            return local.depth();
        }

        String all(boolean gen) {
            StringBuilder out = new StringBuilder("made ");
            if (gen) {
                out.append(block(1)).append(' ').append(block(2));
            }
            return out.append(made).toString();
        }
    }

    public static void main(String[] args) {
        Gen gen = new Gen();
        System.out.println(gen.all(args.length > 3));
        try {
            System.out.println(gen.all(args.length < 3));
        } catch (NullPointerException e) {
            System.out.println("nothing to copy after " + gen.made);
        }
    }
}
