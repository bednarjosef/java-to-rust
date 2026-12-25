import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.stream.*;

/**
 * Calls the library methods that the helpers under {@code src/support} stand for, and prints what
 * each gives: a line for each call, with the helper's name, what goes in and what comes out,
 * separated by tabs. {@code tests/support.rs} has the helpers do the same.
 *
 * <p>Numbers with a point are printed as their bits, and texts as the hex digits of their UTF-8.
 *
 * <p>Usage: {@code java SupportCases.java [CASES [SEED]]}, with the number of random cases for
 * each helper.
 */
public class SupportCases {
    static final StringBuilder out = new StringBuilder();
    static int cases = 400;
    static Random random = new Random(7);

    static void line(Object... parts) {
        for (int i = 0; i < parts.length; i++) {
            out.append(i == 0 ? "" : "\t").append(parts[i]);
        }
        out.append('\n');
        if (out.length() > 1 << 16) {
            flush();
        }
    }

    static void flush() {
        byte[] bytes = out.toString().getBytes(StandardCharsets.UTF_8);
        System.out.write(bytes, 0, bytes.length);
        System.out.flush();
        out.setLength(0);
    }

    static String bits(double x) {
        return Long.toHexString(Double.doubleToLongBits(x));
    }

    static String bits(float x) {
        return Integer.toHexString(Float.floatToIntBits(x));
    }

    static String text(String s) {
        return HexFormat.of().formatHex(s.getBytes(StandardCharsets.UTF_8));
    }

    static String texts(Collection<String> parts) {
        return parts.stream().map(SupportCases::text).collect(Collectors.joining(","));
    }

    static String numbers(double[] list) {
        return Arrays.stream(list).mapToObj(SupportCases::bits).collect(Collectors.joining(","));
    }

    public static void main(String[] args) {
        if (args.length > 0) {
            cases = Integer.parseInt(args[0]);
        }
        if (args.length > 1) {
            random = new Random(Long.parseLong(args[1]));
        }
        decimals();
        formats();
        sums();
        numbers();
        randoms();
        heaps();
        texts();
        characters();
        inputs();
        searches();
        hashes();
        maps();
        flush();
    }

    // ---- numbers as texts

    static final double[] SPECIAL = {0.0, -0.0, 1, -1, 0.1, 0.5, 1.5, 2.5, 1e-3, 1e-4, 9.999e-4, 0.001, 123456.789, 9999999,
            9999999.999, 1e7, 1.0E10, 12345678, 1e21, 1e22, 1e23, 2e-3, 100, 1000000, Double.MIN_VALUE, Double.MAX_VALUE,
            Double.MIN_NORMAL, 2.2250738585072011e-308, 2e-323, 1.0E-5, 0.3, 0.1 + 0.2, 1.0 / 3, 2.0 / 3, 1.005, 2.675,
            0.125, 0.375, 0.0625, 1e15, 1e16, 1e17, 9007199254740993.0, 4.35, 4.349999999999999, 0.045, 0.45, 9.5, 99.5,
            0.95, 0.995, 9.995, 99.995, 0.05, 0.005, 0.0005, 0.049999, Double.NaN, Double.POSITIVE_INFINITY,
            Double.NEGATIVE_INFINITY, Math.PI, Math.E, 5e-324, 1.7976931348623157E308, 4.9E-324, 8.41E21, 2.0E-3,
            9.0E15, 2.3E-308, 5.0E-5, 8.5, 0.15, 0.25, 0.35, 1.45, 1e-10, 123456789012345680.0};

    static double number() {
        return switch (random.nextInt(9)) {
            case 0 -> Double.longBitsToDouble(random.nextLong());
            case 1 -> random.nextInt(2000) - 1000;
            case 2 -> (random.nextInt(2_000_001) - 1_000_000) / Math.pow(10, random.nextInt(9));
            case 3 -> random.nextDouble();
            case 4 -> random.nextGaussian() * Math.pow(10, random.nextInt(12));
            case 5 -> Math.pow(2, random.nextInt(200) - 100);
            case 6 -> Double.parseDouble((random.nextInt(99) + 1) + "e" + (random.nextInt(60) - 30));
            case 7 -> (random.nextInt(200_000) + 0.5) / Math.pow(10, random.nextInt(6));
            default -> SPECIAL[random.nextInt(SPECIAL.length)];
        };
    }

    static void decimals() {
        for (int i = 0; i < cases * 4 + SPECIAL.length; i++) {
            double x = i < SPECIAL.length ? SPECIAL[i] : number();
            line("decimal", bits(x), Double.toString(x));
            float f = random.nextInt(4) == 0 ? Float.intBitsToFloat(random.nextInt()) : (float) x;
            line("decimal_f32", bits(f), Float.toString(f));
        }
    }

    static void formats() {
        String[] flags = {"", "", "", "", "10", "12", "-12", "+", "010", "+12", "3"};
        for (int i = 0; i < cases * 8 + SPECIAL.length * 6; i++) {
            double x = i < SPECIAL.length * 6 ? SPECIAL[i % SPECIAL.length] : number();
            int places = i < SPECIAL.length * 6 ? i / SPECIAL.length : random.nextInt(random.nextInt(4) == 0 ? 20 : 5);
            String flag = flags[random.nextInt(flags.length)];
            line("fixed", flag, places, bits(x), String.format("%" + flag + "." + places + "f", x));
            line("scientific", flag, places, bits(x), String.format("%" + flag + "." + places + "e", x));
            line("fixed_grouped", flag, places, bits(x), String.format("%," + flag + "." + places + "f", x));
            long n = switch (random.nextInt(4)) {
                case 0 -> random.nextLong();
                case 1 -> random.nextInt(2000) - 1000;
                case 2 -> random.nextInt();
                default -> new long[] {0, 999, 1000, -999, -1000, 1000000, Long.MIN_VALUE, Long.MAX_VALUE}[random.nextInt(8)];
            };
            line("grouped", flag, n, String.format("%," + flag + "d", n));
        }
    }

    static void sums() {
        for (int i = 0; i < cases; i++) {
            double[] list = new double[random.nextInt(i % 8 == 0 ? 300 : 8)];
            int kind = random.nextInt(4);
            for (int j = 0; j < list.length; j++) {
                list[j] = kind == 0 ? number() : kind == 1 ? random.nextInt(1000) / 10.0 : kind == 2 ? random.nextGaussian() * 1e10
                        : random.nextInt(20) == 0 ? Double.MAX_VALUE : random.nextDouble();
            }
            line("sum_f64", numbers(list), bits(DoubleStream.of(list).sum()));
            line("average_f64", numbers(list), DoubleStream.of(list).average().isPresent()
                    ? bits(DoubleStream.of(list).average().getAsDouble()) : "none");
            long[] whole = random.longs(list.length).map(n -> n >> random.nextInt(64)).toArray();
            line("average", Arrays.stream(whole).mapToObj(Long::toString).collect(Collectors.joining(",")),
                    LongStream.of(whole).average().isPresent() ? bits(LongStream.of(whole).average().getAsDouble()) : "none");
        }
    }

    static void numbers() {
        for (int i = 0; i < cases * 4 + SPECIAL.length; i++) {
            double x = i < SPECIAL.length ? SPECIAL[i] : random.nextInt(3) == 0 ? (random.nextInt(40) - 20) / 2.0
                    : random.nextInt(5) == 0 ? Math.nextAfter(0.5, random.nextInt(3) - 1.0) : number();
            double y = random.nextInt(4) == 0 ? x : number();
            float f = (float) x;
            float g = (float) y;
            line("round", bits(x), Math.round(x));
            line("round_f32", bits(f), Math.round(f));
            line("sign", bits(x), bits(Math.signum(x)));
            line("fmin", bits(x), bits(y), bits(Math.min(x, y)));
            line("fmax", bits(x), bits(y), bits(Math.max(x, y)));
            line("fmin_f32", bits(f), bits(g), bits(Math.min(f, g)));
            line("fmax_f32", bits(f), bits(g), bits(Math.max(f, g)));
            int a = whole();
            int b = whole();
            long c = random.nextInt(3) == 0 ? Long.MIN_VALUE + random.nextInt(2) : (long) whole() * whole();
            long d = random.nextInt(3) == 0 ? random.nextInt(5) - 2 : (long) whole() * whole();
            if (b != 0) {
                line("floor_div", a, b, Math.floorDiv(a, b));
                line("floor_mod", a, b, Math.floorMod(a, b));
            }
            if (d != 0) {
                line("floor_div_i64", c, d, Math.floorDiv(c, d));
                line("floor_mod_i64", c, d, Math.floorMod(c, d));
            }
            line("highest_one", a, Integer.highestOneBit(a));
            line("highest_one_i64", c, Long.highestOneBit(c));
        }
    }

    static int whole() {
        return switch (random.nextInt(4)) {
            case 0 -> random.nextInt();
            case 1 -> new int[] {Integer.MIN_VALUE, Integer.MAX_VALUE, -1, 0, 1, Integer.MIN_VALUE + 1}[random.nextInt(6)];
            default -> random.nextInt(41) - 20;
        };
    }

    // ---- random numbers and queues

    static void randoms() {
        for (int i = 0; i < cases / 2; i++) {
            long seed = i < 3 ? i - 1 : i % 3 == 0 ? random.nextInt(1000) : random.nextLong();
            Random r = new Random(seed);
            StringJoiner calls = new StringJoiner(" ");
            StringJoiner results = new StringJoiner(" ");
            for (int j = 0; j < 40; j++) {
                switch (random.nextInt(9)) {
                    case 0 -> {
                        calls.add("i");
                        results.add("" + r.nextInt());
                    }
                    case 1 -> {
                        int end = random.nextInt(3) == 0 ? 1 << random.nextInt(31) : random.nextInt(4) == 0
                                ? Integer.MAX_VALUE - random.nextInt(1 << 30) : 1 + random.nextInt(100);
                        calls.add("b" + end);
                        results.add("" + r.nextInt(end));
                    }
                    case 2 -> {
                        int start = whole();
                        int end = whole();
                        if (start >= end) {
                            continue;
                        }
                        calls.add("w" + start + ":" + end);
                        results.add("" + r.nextInt(start, end));
                    }
                    case 3 -> {
                        calls.add("l");
                        results.add("" + r.nextLong());
                    }
                    case 4 -> {
                        calls.add("d");
                        results.add(bits(r.nextDouble()));
                    }
                    case 5 -> {
                        calls.add("f");
                        results.add(bits(r.nextFloat()));
                    }
                    case 6 -> {
                        calls.add("z");
                        results.add("" + r.nextBoolean());
                    }
                    case 7 -> {
                        calls.add("g");
                        results.add(bits(r.nextGaussian()));
                    }
                    default -> {
                        List<Integer> list = IntStream.range(0, random.nextInt(12)).boxed().collect(Collectors.toList());
                        calls.add("s" + list.size());
                        Collections.shuffle(list, r);
                        results.add("" + list.stream().map(String::valueOf).collect(Collectors.joining(",")));
                    }
                }
            }
            line("random", seed, calls, results);
        }
    }

    record Task(int rank, int id) implements Comparable<Task> {
        @Override
        public int compareTo(Task o) {
            return Integer.compare(rank, o.rank);
        }

        @Override
        public String toString() {
            return rank + ":" + id;
        }
    }

    static void heaps() {
        for (int i = 0; i < cases / 2; i++) {
            PriorityQueue<Task> queue = new PriorityQueue<>();
            int ranks = 1 + random.nextInt(i % 2 == 0 ? 6 : 100);
            StringJoiner calls = new StringJoiner(" ");
            StringJoiner results = new StringJoiner(" ");
            if (random.nextInt(3) == 0) {
                List<Task> start = new ArrayList<>();
                for (int j = random.nextInt(40); j > 0; j--) {
                    start.add(new Task(random.nextInt(ranks), start.size() + 1000));
                }
                queue = new PriorityQueue<>(start);
                calls.add("n" + start.stream().map(Task::toString).collect(Collectors.joining(",")));
            }
            for (int j = 0; j < 60; j++) {
                switch (random.nextInt(10)) {
                    case 0, 1, 2, 3, 4, 5 -> {
                        Task t = new Task(random.nextInt(ranks), j);
                        queue.add(t);
                        calls.add("a" + t);
                    }
                    case 6, 7, 8 -> {
                        calls.add("p");
                        results.add("" + queue.poll());
                    }
                    default -> {
                        if (random.nextInt(4) == 0) {
                            int m = 2 + random.nextInt(4);
                            queue.removeIf(t -> t.id % m == 0);
                            calls.add("f" + m);
                        } else if (!queue.isEmpty()) {
                            int at = random.nextInt(queue.size());
                            Task gone = new ArrayList<>(queue).get(at);
                            // `remove` finds the element with `equals`, and no two are equal here.
                            queue.remove(gone);
                            calls.add("r" + at);
                        }
                    }
                }
            }
            results.add(queue.stream().map(Task::toString).collect(Collectors.joining(",")));
            line("heap", calls, results);
        }
    }

    // ---- texts

    static final String[] ALPHABETS = {"ab, ;\t", "ab", " ,", "a\u00e9\u4e2d\ud83d\ude00 ,", "abcABC\u00df\u0130\u03a3", " \u00a0\u2003\u001c\n,x"};

    static String word(String alphabet, int most) {
        int[] letters = alphabet.codePoints().toArray();
        StringBuilder s = new StringBuilder();
        for (int n = random.nextInt(most + 1); n > 0; n--) {
            s.appendCodePoint(letters[random.nextInt(letters.length)]);
        }
        return s.toString();
    }

    /** Where Java throws, a case says that the helper fails: it panics, whatever it says. */
    static void texts() {
        for (int i = 0; i < cases * 3; i++) {
            String alphabet = ALPHABETS[random.nextInt(ALPHABETS.length)];
            String s = word(alphabet, 14);
            String t = word(alphabet, random.nextInt(3) == 0 ? 14 : 2);
            line("length", text(s), s.length());
            line("compare_text", text(s), text(t), s.compareTo(t));
            for (int j = 0; j < 3; j++) {
                int from = random.nextInt(s.length() + 1);
                int to = random.nextInt(s.length() + 1);
                if (from <= to && whole(s, from) && whole(s, to)) {
                    line("substring", text(s), from, to, text(s.substring(from, to)));
                }
                int past = s.length() + 1 + random.nextInt(3);
                line("substring", text(s), from, past, "fails");
                line("substring", text(s), past, past, "fails");
                line("char_at", text(s), past, "fails");
                if (from < s.length() && whole(s, from) && whole(s, from + 1)) {
                    line("char_at", text(s), from, (int) s.charAt(from));
                }
                if (whole(s, from)) {
                    line("index_of_from", text(s), text(t), from, s.indexOf(t, from));
                    line("last_index_of_from", text(s), text(t), from, s.lastIndexOf(t, from));
                }
            }
            line("index_of_from", text(s), text(t), -2, s.indexOf(t, -2));
            line("last_index_of_from", text(s), text(t), -1, s.lastIndexOf(t, -1));
            line("last_index_of_from", text(s), text(t), s.length() + 3, s.lastIndexOf(t, s.length() + 3));
            line("index_of_from", text(s), text(t), s.length() + 3, s.indexOf(t, s.length() + 3));
            line("position", text(s), text(t), s.indexOf(t), s.lastIndexOf(t));
            line("hash_text", text(s), s.hashCode());
            line("upper", text(s), text(s.toUpperCase(Locale.ROOT)));
            line("lower", text(s), text(s.toLowerCase(Locale.ROOT)));
            line("split", text(s), "text", texts(List.of(s.split(","))));
            line("split", text(s), "one", texts(List.of(s.split("[,;]"))));
            line("split", text(s), "spaces", texts(List.of(s.split("\\s+"))));
            line("split", text(s), "around", texts(List.of(s.split("\\s*,\\s*"))));
            line("split", text(s), "limit3", texts(List.of(s.split("\\s+", 3))));
            line("split", text(s), "limit1", texts(List.of(s.split("\\s+", 1))));
            line("replace_runs", text(s), "one", text(s.replaceAll("[,;]", "<>")));
            line("replace_runs", text(s), "many", text(s.replaceAll("\\s+", "_")));
            line("join", texts(List.of(s, t, s)), text(String.join(", ", s, t, s)));
        }
    }

    /** Whether {@code at} is not between the two halves of a character. */
    static boolean whole(String s, int at) {
        return at == 0 || at >= s.length() || !Character.isLowSurrogate(s.charAt(at));
    }

    static void inputs() {
        String[] words = {"5", "-17", "+3", "007", "99999999999", "1,234", "1,234,567", "12,34", "0,123", "1,234.5", "1.5", ".5", "2.",
                "1e3", "-2.5E-3", "NaN", "nan", "inf", "Infinity", "-Infinity", "abc", "\u00e9t\u00e9", "3x", "1_000", "0x10", "--4", "1.2,345", "e5"};
        String[] spaces = {" ", " ", "  ", "\n", "\n", "\n\n", "\r\n", "\t", "\u00a0", " \n", "\u001c", "\u2028", "\r"};
        for (int i = 0; i < cases / 4; i++) {
            StringBuilder given = new StringBuilder();
            int kinds = random.nextInt(3) == 0 ? words.length : 9;
            int gaps = random.nextInt(3) == 0 ? spaces.length : 6;
            for (int n = random.nextInt(14); n > 0; n--) {
                given.append(random.nextInt(8) == 0 ? "" : words[random.nextInt(kinds)]).append(spaces[random.nextInt(gaps)]);
            }
            if (random.nextInt(3) == 0) {
                given.append("end");
            }
            Scanner in = new Scanner(given.toString());
            StringJoiner calls = new StringJoiner(" ");
            StringJoiner results = new StringJoiner(" ");
            for (int n = 0; n < 24; n++) {
                String call = List.of("line", "word", "int", "long", "double", "line?", "word?", "int?", "double?").get(random.nextInt(9));
                calls.add(call);
                String result;
                try {
                    result = switch (call) {
                        case "line" -> "-" + text(in.nextLine());
                        case "word" -> text(in.next());
                        case "int" -> "" + in.nextInt();
                        case "long" -> "" + in.nextLong();
                        case "double" -> bits(in.nextDouble());
                        case "line?" -> "" + in.hasNextLine();
                        case "word?" -> "" + in.hasNext();
                        case "int?" -> "" + in.hasNextInt();
                        default -> "" + in.hasNextDouble();
                    };
                } catch (NoSuchElementException e) {
                    result = "none";
                }
                results.add(result);
            }
            line("input", text(given.toString()), calls, results);
        }
    }

    /** All characters that a {@code char} holds alone. */
    static void characters() {
        for (int c = 0; c < 0x10000; c++) {
            if (!Character.isSurrogate((char) c)) {
                char upper = Character.toUpperCase((char) c);
                char lower = Character.toLowerCase((char) c);
                if (upper != c || lower != c) {
                    line("change_case", c, (int) upper, (int) lower);
                }
                if (Character.isWhitespace((char) c) || Character.isSpaceChar((char) c) || c < 256) {
                    line("is_space", c, Character.isWhitespace((char) c));
                }
            }
        }
    }

    static void searches() {
        for (int i = 0; i < cases; i++) {
            int[] list = random.ints(random.nextInt(20), 0, 12).sorted().toArray();
            int x = random.nextInt(14) - 1;
            String shown = Arrays.stream(list).mapToObj(String::valueOf).collect(Collectors.joining(","));
            line("binary_search", shown, x, Arrays.binarySearch(list, x));
            int from = random.nextInt(list.length + 1);
            int to = from + random.nextInt(8);
            line("copy_range", shown, from, to, Arrays.stream(Arrays.copyOfRange(list, from, to))
                    .mapToObj(String::valueOf).collect(Collectors.joining(",")));
            if (list.length > 0) {
                int n = random.nextInt(list.length + 1);
                int a = random.nextInt(list.length - n + 1);
                int b = random.nextInt(list.length - n + 1);
                int[] copy = list.clone();
                System.arraycopy(copy, a, copy, b, n);
                line("clone_within", shown, a, b, n, Arrays.stream(copy).mapToObj(String::valueOf).collect(Collectors.joining(",")));
            }
            record Item(int rank, int id) {}
            List<Item> items = IntStream.range(0, list.length).mapToObj(j -> new Item(random.nextInt(5), j)).toList();
            line("first_max_by", items.stream().map(it -> it.rank + ":" + it.id).collect(Collectors.joining(",")),
                    items.stream().max(Comparator.comparingInt(Item::rank)).map(Item::id).orElse(-1),
                    items.stream().min(Comparator.comparingInt(Item::rank)).map(Item::id).orElse(-1),
                    items.isEmpty() ? -1 : Collections.max(items, Comparator.comparingInt(Item::rank)).id);
        }
    }

    // ---- hashes, and the maps that they order

    static void hashes() {
        for (int i = 0; i < cases; i++) {
            double x = i < SPECIAL.length ? SPECIAL[i] : number();
            float f = (float) x;
            long n = random.nextLong() >> random.nextInt(64);
            line("hash_f64", bits(x), Double.hashCode(x));
            line("hash_f32", bits(f), Float.hashCode(f));
            line("hash_i64", n, Long.hashCode(n));
            line("hash_other", Boolean.hashCode(true), Boolean.hashCode(false), Character.hashCode('x'),
                    Byte.hashCode((byte) -5), Short.hashCode((short) -300), Objects.hashCode(null));
            List<Integer> list = IntStream.range(0, random.nextInt(6)).mapToObj(j -> random.nextInt(9) == 0 ? null : whole()).collect(Collectors.toList());
            line("hash_list", list.stream().map(String::valueOf).collect(Collectors.joining(",")), list.hashCode(),
                    new HashSet<>(list).hashCode());
            String s = word("abAB", 5);
            line("hash_entry", text(s), n, Map.entry(s, n).hashCode());
        }
    }

    /** Keys of one kind; many of their hashes end alike, so that chains get long. */
    interface Keys {
        Object key(int n);
    }

    static final Map<String, Keys> KEYS = new LinkedHashMap<>();

    static {
        KEYS.put("int", n -> n % 50 - 10);
        KEYS.put("wide", n -> n * 7919);
        KEYS.put("steps", n -> n % 40 * 64);
        KEYS.put("steep", n -> n % 90 * 4096);
        KEYS.put("powers", n -> 1 << n % 31);
        KEYS.put("long", n -> (long) (n % 60) << 32 | n % 60 ^ n % 3);
        KEYS.put("char", n -> (char) ('a' + n % 40));
        KEYS.put("text", n -> "key" + n % 200);
        KEYS.put("twins", n -> {
            // `Aa` and `BB` have the same hash.
            StringBuilder s = new StringBuilder();
            for (int i = 0; i < 5; i++) {
                s.append((n >> i & 1) == 0 ? "Aa" : "BB");
            }
            return n % 3 == 0 ? s.append(n % 7).toString() : s.toString();
        });
    }

    static String shown(Object key) {
        return key instanceof Character c ? "" + (int) c : key.toString();
    }

    static String shown(Collection<?> keys) {
        return keys.stream().map(SupportCases::shown).collect(Collectors.joining(","));
    }

    /**
     * Maps and sets that get the same calls. After each {@code o} in the calls comes the order of
     * the keys then.
     */
    static void maps() {
        for (int i = 0; i < cases * 2; i++) {
            String kind = List.copyOf(KEYS.keySet()).get(i % KEYS.size());
            Keys keys = KEYS.get(kind);
            int size = random.nextInt(3) == 0 ? random.nextInt(200) : -1;
            Map<Object, Integer> map = i % 4 == 3 ? new LinkedHashMap<>() : size < 0 ? new HashMap<>() : new HashMap<>(size);
            Set<Object> set = i % 4 == 3 ? new LinkedHashSet<>() : size < 0 ? new HashSet<>() : new HashSet<>(size);
            StringJoiner calls = new StringJoiner(" ");
            StringJoiner orders = new StringJoiner(" ");
            int range = random.nextInt(3) == 0 ? 12 : random.nextInt(2) == 0 ? 100 : 2000;
            int often = random.nextInt(8);
            for (int n = random.nextInt(i % 5 == 0 ? 800 : 80); n >= 0; n--) {
                Object k = keys.key(random.nextInt(range));
                int which = random.nextInt(4) == 0 ? often : random.nextInt(300);
                String call = shown(k);
                switch (which) {
                    case 0 -> {
                        map.computeIfAbsent(k, x -> 1);
                        call = "c" + call;
                    }
                    case 1 -> {
                        map.merge(k, 1, Integer::sum);
                        call = "m" + call;
                    }
                    case 2, 4 -> {
                        map.remove(k);
                        set.remove(k);
                        call = "r" + call;
                    }
                    case 3 -> {
                        map.putIfAbsent(k, 1);
                        call = "a" + call;
                    }
                    case 5 -> {
                        map.compute(k, (x, old) -> old == null ? Integer.valueOf(1) : old % 3 == 0 ? null : Integer.valueOf(old + 1));
                        call = "u" + call;
                    }
                    case 6 -> {
                        if (random.nextInt(4) != 0) {
                            continue;
                        }
                        int m = 2 + random.nextInt(4);
                        map.keySet().removeIf(x -> x.hashCode() % m == 0);
                        set.removeIf(x -> x.hashCode() % m == 0);
                        call = "f" + m;
                    }
                    case 20, 21, 22 -> {
                        Set<Object> more = new LinkedHashSet<>();
                        for (int j = random.nextInt(40); j > 0; j--) {
                            more.add(keys.key(random.nextInt(range)));
                        }
                        Map<Object, Integer> entries = new LinkedHashMap<>();
                        more.forEach(x -> entries.put(x, 1));
                        map.putAll(entries);
                        set.addAll(more);
                        call = "P" + shown(more);
                    }
                    case 23 -> {
                        map = i % 4 == 3 ? new LinkedHashMap<>(map) : new HashMap<>(map);
                        set = i % 4 == 3 ? new LinkedHashSet<>(set) : new HashSet<>(set);
                        call = "K";
                    }
                    case 24 -> {
                        if (random.nextInt(3) == 0) {
                            map.clear();
                            set.clear();
                            call = "C";
                        } else {
                            call = "o";
                            orders.add(shown(map.keySet())).add(shown(set));
                        }
                    }
                    default -> {
                        map.put(k, 1);
                        set.add(k);
                        call = "p" + call;
                    }
                }
                calls.add(call);
            }
            orders.add(shown(map.keySet())).add(shown(set));
            line(i % 4 == 3 ? "linked" : "chained", kind, size, calls, orders);
        }
    }
}
