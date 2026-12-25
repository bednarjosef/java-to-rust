import java.util.*;
import java.util.stream.*;

/** Streams whose functions can fail, in all the ways that a stream can end. */
public class FailingStreams {
    static double weight(String s) {
        if (s.isEmpty()) {
            throw new IllegalStateException("empty");
        }
        return s.length() * 1.5;
    }

    static int digit(int c) {
        if (c < '0' || c > '9') {
            throw new IllegalArgumentException("no digit: " + (char) c);
        }
        return c - '0';
    }

    static String heavy(List<String> l) {
        return l.stream().filter(s -> weight(s) > 2).map(s -> s + weight(s)).collect(Collectors.joining(","));
    }

    static void each(List<String> l) {
        l.forEach(s -> System.out.print(weight(s) + " "));
        System.out.println();
    }

    static String of(int how, List<String> l) {
        switch (how) {
            case 0:
                return "sum " + l.stream().mapToDouble(FailingStreams::weight).sum();
            case 1:
                return "max " + l.stream().mapToDouble(s -> weight(s)).max().getAsDouble();
            case 2:
                return "all " + l.stream().map(s -> weight(s)).collect(Collectors.toList());
            case 3:
                return "any " + l.stream().anyMatch(s -> weight(s) > 3);
            case 4:
                return "heavy " + heavy(l);
            case 5:
                return "sorted " + l.stream().map(s -> weight(s)).sorted(Comparator.reverseOrder()).toList();
            case 6:
                return "grouped " + new TreeMap<>(l.stream().collect(Collectors.groupingBy(s -> weight(s) > 2)));
            default:
                each(l);
                return "each";
        }
    }

    /** A formula, one of whose parts has the name that a formatter usually has. */
    interface Expr {
        double eval();
    }

    record Num(double v) implements Expr {
        public double eval() {
            return v;
        }

        @Override
        public String toString() {
            return "" + v;
        }
    }

    record Call(String f, List<Expr> args) implements Expr {
        public double eval() {
            return switch (f) {
                case "max" -> args.stream().mapToDouble(Expr::eval).max().orElse(0);
                case "sum" -> args.stream().mapToDouble(a -> a.eval()).sum();
                default -> throw new IllegalStateException("no function " + f);
            };
        }

        @Override
        public String toString() {
            StringBuilder sb = new StringBuilder(f).append('(');
            for (int i = 0; i < args.size(); i++) {
                if (i > 0) {
                    sb.append(", ");
                }
                sb.append(args.get(i));
            }
            return sb.append(')').toString();
        }
    }

    public static void main(String[] args) {
        for (List<String> l : List.of(List.of("a", "bcd"), List.of("x", ""))) {
            for (int how = 0; how < 8; how++) {
                try {
                    System.out.println(of(how, l));
                } catch (IllegalStateException e) {
                    System.out.println("no " + e.getMessage());
                }
            }
        }
        for (String s : new String[] {"1204", "12x"}) {
            try {
                System.out.println(s.chars().map(c -> digit(c)).sum());
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
        Expr two = new Num(2);
        Expr all = new Call("max", List.of(two, new Call("sum", List.of(two, new Num(1.5)))));
        System.out.println(all + " = " + all.eval());
        try {
            System.out.println(new Call("min", List.of(all)).eval());
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}
