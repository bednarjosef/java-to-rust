/** Local classes that extend each other: what they catch from the method is there once. */
public class LocalsHandedUp {
    private int made;

    abstract static class Shape {
        private final String named = describe();

        abstract String describe();

        String named() {
            return named;
        }
    }

    String run(String prefix, int times) {
        class Plain {
            final int id;

            Plain(int id) {
                this.id = id + made++;
            }

            String show() {
                return prefix + id;
            }
        }
        class Twice extends Plain {
            Twice() {
                super(times * 10);
            }

            @Override
            String show() {
                return super.show() + "/" + prefix + times + made;
            }
        }
        class Silent extends Plain {
            Silent(int id) {
                super(id);
            }
        }
        return new Plain(1).show() + " " + new Twice().show() + " " + new Silent(7).show();
    }

    String early(String text) {
        return new Shape() {
            @Override
            String describe() {
                return "early " + text + made;
            }
        }.named();
    }

    public static void main(String[] args) {
        LocalsHandedUp all = new LocalsHandedUp();
        System.out.println(all.run("p", 2));
        System.out.println(all.run("q", args.length + 3));
        System.out.println(all.early("one"));
    }
}
