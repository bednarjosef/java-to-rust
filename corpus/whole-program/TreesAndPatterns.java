import java.util.*;
import java.util.function.*;
import java.util.stream.*;

public class TreesAndPatterns {
    /** A tree of its own with an iterator, generic and bounded. */
    static class Tree<K extends Comparable<K>, V> implements Iterable<Tree.Node<K, V>> {
        static final class Node<K, V> {
            final K key;
            V value;
            Node<K, V> left, right;

            Node(K key, V value) {
                this.key = key;
                this.value = value;
            }
        }

        private Node<K, V> root;
        private int size;

        void put(K key, V value) {
            root = put(root, key, value);
        }

        private Node<K, V> put(Node<K, V> at, K key, V value) {
            if (at == null) {
                size++;
                return new Node<>(key, value);
            }
            int c = key.compareTo(at.key);
            if (c < 0) {
                at.left = put(at.left, key, value);
            } else if (c > 0) {
                at.right = put(at.right, key, value);
            } else {
                at.value = value;
            }
            return at;
        }

        Optional<V> get(K key) {
            Node<K, V> at = root;
            while (at != null) {
                int c = key.compareTo(at.key);
                if (c == 0) {
                    return Optional.of(at.value);
                }
                at = c < 0 ? at.left : at.right;
            }
            return Optional.empty();
        }

        int depth() {
            return depth(root);
        }

        private static int depth(Node<?, ?> n) {
            return n == null ? 0 : 1 + Math.max(depth(n.left), depth(n.right));
        }

        @Override
        public Iterator<Node<K, V>> iterator() {
            Deque<Node<K, V>> open = new ArrayDeque<>();
            for (Node<K, V> n = root; n != null; n = n.left) {
                open.push(n);
            }
            return new Iterator<Node<K, V>>() {
                @Override
                public boolean hasNext() {
                    return !open.isEmpty();
                }

                @Override
                public Node<K, V> next() {
                    Node<K, V> n = open.pop();
                    for (Node<K, V> m = n.right; m != null; m = m.left) {
                        open.push(m);
                    }
                    return n;
                }
            };
        }
    }

    sealed interface Expr {
    }

    record Num(int value) implements Expr {
    }

    record Neg(Expr of) implements Expr {
    }

    record Bin(char op, Expr l, Expr r) implements Expr {
    }

    static int eval(Expr e) {
        return switch (e) {
            case Num(int v) -> v;
            case Neg(Num(int v)) -> -v;
            case Neg(var of) -> -eval(of);
            case Bin(char op, Expr l, Expr r) when op == '+' -> eval(l) + eval(r);
            case Bin(char op, Expr l, Expr r) when op == '*' -> eval(l) * eval(r);
            case Bin b -> throw new IllegalArgumentException("operator " + b.op());
        };
    }

    static class Parser {
        private final String text;
        private int at;

        Parser(String text) {
            this.text = text;
        }

        Expr sum() {
            Expr left = product();
            while (at < text.length() && text.charAt(at) == '+') {
                at++;
                left = new Bin('+', left, product());
            }
            return left;
        }

        private Expr product() {
            Expr left = atom();
            while (at < text.length() && text.charAt(at) == '*') {
                at++;
                left = new Bin('*', left, atom());
            }
            return left;
        }

        private Expr atom() {
            char c = text.charAt(at++);
            if (c == '-') {
                return new Neg(atom());
            }
            if (c == '(') {
                Expr inner = sum();
                at++;
                return inner;
            }
            int v = c - '0';
            while (at < text.length() && Character.isDigit(text.charAt(at))) {
                v = v * 10 + (text.charAt(at++) - '0');
            }
            return new Num(v);
        }
    }

    interface Shape {
        double area();

        default int sides() {
            return 0;
        }
    }

    enum Planet implements Shape {
        MARS(3.4), EARTH(6.4) {
            @Override
            public int sides() {
                return 1;
            }
        };

        private static final Map<Character, Planet> BY_INITIAL = new HashMap<>();

        static {
            for (Planet p : values()) {
                BY_INITIAL.put(p.name().charAt(0), p);
            }
        }

        private final double radius;

        Planet(double radius) {
            this.radius = radius;
        }

        @Override
        public double area() {
            return 4 * Math.PI * radius * radius;
        }

        static Planet of(char c) {
            return BY_INITIAL.get(c);
        }
    }

    static int sum(Integer... of) {
        int s = 0;
        for (int i : of) {
            s += i;
        }
        return s;
    }

    static <T, R> List<R> map(List<? extends T> of, Function<? super T, ? extends R> f) {
        List<R> out = new ArrayList<>();
        for (T t : of) {
            out.add(f.apply(t));
        }
        return out;
    }

    class Counter {
        int n = start;

        Counter step() {
            n += start;
            total += n;
            return this;
        }
    }

    private final int start;
    private int total;

    TreesAndPatterns(int start) {
        this.start = start;
    }

    public static void main(String[] args) {
        Tree<String, Integer> tree = new Tree<>();
        for (String w : "the quick brown fox jumps over the lazy dog".split(" ")) {
            tree.put(w, tree.get(w).orElse(0) + 1);
        }
        for (Tree.Node<String, Integer> n : tree) {
            System.out.print(n.key + "=" + n.value + " ");
        }
        System.out.println(tree.size + " " + tree.depth());

        System.out.println(eval(new Parser("2*(3+4)+-5*10").sum()) + " " + new Parser("1+-2").sum());
        try {
            eval(new Bin('/', new Num(1), new Num(2)));
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }

        System.out.printf("%.2f %d %s%n", Planet.of('E').area(), Planet.of('E').sides() + Planet.MARS.sides(), Planet.of('X'));
        EnumMap<Planet, List<Integer>> moons = new EnumMap<>(Planet.class);
        moons.computeIfAbsent(Planet.EARTH, p -> new ArrayList<>()).add(1);
        moons.computeIfAbsent(Planet.MARS, p -> new ArrayList<>()).addAll(List.of(2, 3));
        System.out.println(moons + " " + EnumSet.complementOf(EnumSet.of(Planet.MARS)));

        System.out.println(sum() + " " + sum(1, 2, 3) + " " + map(List.of(1, 2, 3), i -> "n" + i * i));
        TreesAndPatterns mix = new TreesAndPatterns(3);
        TreesAndPatterns.Counter counter = mix.new Counter();
        counter.step().step();
        System.out.println(counter.n + " " + mix.total);

        Map<Boolean, Long> parts = IntStream.range(0, 10).boxed().collect(Collectors.partitioningBy(i -> i % 3 == 0, Collectors.counting()));
        System.out.println(parts);
        Map<Integer, String> byLength = Stream.of("a", "bb", "cc", "ddd").collect(Collectors.toMap(String::length, s -> s, (x, y) -> x + y, TreeMap::new));
        System.out.println(byLength);
        int[][] grid = new int[3][4];
        for (int[] row : grid) {
            Arrays.fill(row, 7);
        }
        grid[1][2] = 1;
        System.out.println(Arrays.deepToString(grid) + " " + Arrays.stream(grid).mapToInt(r -> Arrays.stream(r).sum()).max().getAsInt());
        UnaryOperator<String> twice = s -> s + s;
        Function<String, Integer> size = twice.andThen(String::length);
        System.out.println(size.apply("abc") + " " + Stream.iterate(1, x -> x * 2).limit(8).map(String::valueOf).collect(Collectors.joining(",", "<", ">")));
        Object[] things = {1, "two", 3.0, 'c', null, List.of(4), Planet.MARS, 5L};
        StringBuilder kinds = new StringBuilder();
        for (Object o : things) {
            kinds.append(switch (o) {
                case null -> "null";
                case Integer i when i > 0 -> "int";
                case Integer i -> "negative";
                case String s -> "text" + s.length();
                case Character c -> "char";
                case List<?> l -> "list" + l.size();
                case Planet p -> p.name().toLowerCase();
                default -> o.toString();
            }).append(' ');
        }
        System.out.println(kinds.toString().trim());
    }
}
