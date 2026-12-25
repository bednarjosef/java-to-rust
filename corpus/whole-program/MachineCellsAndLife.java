import java.util.*;
import java.util.function.*;

public class MachineCellsAndLife {
    enum Code {
        PUSH(1), ADD(0), MUL(0), SUB(0), DUP(0), SWAP(0), JNZ(1), PRINT(0), CALL(1), RET(0), HALT(0);

        final int args;

        Code(int args) {
            this.args = args;
        }

        static Code parse(String s) {
            for (Code c : values()) {
                if (c.name().equalsIgnoreCase(s)) {
                    return c;
                }
            }
            throw new NoSuchElementException("no code " + s);
        }
    }

    record Ins(Code code, int arg) {
        static Ins of(String line, Map<String, Integer> labels) {
            String[] parts = line.trim().split("\\s+");
            Code code = Code.parse(parts[0]);
            if (parts.length - 1 != code.args) {
                throw new IllegalArgumentException(code + " takes " + code.args + ", not " + (parts.length - 1));
            }
            int arg = 0;
            if (code.args == 1) {
                Integer label = labels.get(parts[1]);
                arg = label != null ? label : Integer.parseInt(parts[1]);
            }
            return new Ins(code, arg);
        }

        @Override
        public String toString() {
            return code.args == 0 ? code.name() : code.name() + " " + arg;
        }
    }

    static class Program {
        private final List<Ins> code = new ArrayList<>();
        private final Map<String, Integer> labels = new HashMap<>();

        static Program parse(String text) {
            Program p = new Program();
            List<String> lines = new ArrayList<>();
            for (String raw : text.split("\n")) {
                String line = raw.strip();
                int hash = line.indexOf('#');
                if (hash >= 0) {
                    line = line.substring(0, hash).strip();
                }
                if (line.isEmpty()) {
                    continue;
                }
                if (line.endsWith(":")) {
                    p.labels.put(line.substring(0, line.length() - 1), lines.size());
                } else {
                    lines.add(line);
                }
            }
            lines.forEach(l -> p.code.add(Ins.of(l, p.labels)));
            return p;
        }
    }

    static class Machine {
        private final long[] stack = new long[16];
        private int top;
        private final Deque<Integer> calls = new ArrayDeque<>();
        private final Program program;
        private final StringBuilder out = new StringBuilder();
        private int steps;

        Machine(Program program) {
            this.program = program;
        }

        private void push(long v) {
            if (top == stack.length) {
                throw new IllegalStateException("stack is full");
            }
            stack[top++] = v;
        }

        private long pop() {
            if (top == 0) {
                throw new IllegalStateException("stack is empty");
            }
            return stack[--top];
        }

        String run(int most) {
            int at = 0;
            while (steps < most) {
                steps++;
                Ins i = program.code.get(at++);
                switch (i.code()) {
                    case PUSH -> push(i.arg());
                    case ADD -> push(pop() + pop());
                    case MUL -> push(pop() * pop());
                    case SUB -> {
                        long b = pop();
                        push(pop() - b);
                    }
                    case DUP -> {
                        long v = pop();
                        push(v);
                        push(v);
                    }
                    case SWAP -> {
                        long b = pop(), a = pop();
                        push(b);
                        push(a);
                    }
                    case JNZ -> {
                        if (pop() != 0) {
                            at = i.arg();
                        }
                    }
                    case PRINT -> out.append(pop()).append(';');
                    case CALL -> {
                        calls.push(at);
                        at = i.arg();
                    }
                    case RET -> at = calls.pop();
                    case HALT -> {
                        return out.toString();
                    }
                }
            }
            throw new IllegalStateException("more than " + most + " steps");
        }
    }

    static class Cell<T> {
        private T value;
        private final List<Consumer<? super T>> watchers = new ArrayList<>();

        Cell(T value) {
            this.value = value;
        }

        void set(T next) {
            if (!Objects.equals(value, next)) {
                value = next;
                watchers.forEach(w -> w.accept(next));
            }
        }

        void watch(Consumer<? super T> w) {
            watchers.add(w);
        }

        T get() {
            return value;
        }
    }

    static int seen;

    static class Life {
        private boolean[][] cells;

        Life(String... rows) {
            cells = new boolean[rows.length][];
            for (int i = 0; i < rows.length; i++) {
                cells[i] = new boolean[rows[i].length()];
                for (int j = 0; j < rows[i].length(); j++) {
                    cells[i][j] = rows[i].charAt(j) == '#';
                }
            }
        }

        private int around(int r, int c) {
            int n = 0;
            for (int i = Math.max(0, r - 1); i <= Math.min(cells.length - 1, r + 1); i++) {
                for (int j = Math.max(0, c - 1); j <= Math.min(cells[i].length - 1, c + 1); j++) {
                    if ((i != r || j != c) && cells[i][j]) {
                        n++;
                    }
                }
            }
            return n;
        }

        void step() {
            boolean[][] next = new boolean[cells.length][];
            for (int i = 0; i < cells.length; i++) {
                next[i] = new boolean[cells[i].length];
                for (int j = 0; j < cells[i].length; j++) {
                    int n = around(i, j);
                    next[i][j] = cells[i][j] ? n == 2 || n == 3 : n == 3;
                }
            }
            cells = next;
        }

        @Override
        public String toString() {
            StringBuilder b = new StringBuilder();
            for (boolean[] row : cells) {
                for (boolean c : row) {
                    b.append(c ? '#' : '.');
                }
                b.append('\n');
            }
            return b.toString();
        }
    }

    public static void main(String[] args) {
        String text = """
                push 1      # the product
                push 6
                again:
                dup
                push -1
                add
                swap
                call show
                dup
                jnz again
                halt
                show:
                print
                ret
                """;
        Program p = Program.parse(text);
        System.out.println(p.code + " " + new TreeMap<>(p.labels));
        System.out.println(new Machine(p).run(1000));
        for (String bad : new String[] {"add", "push", "fly 1", "push x", "again:\ncall again", "l:\npush 1\npush 0\npush 1\njnz l"}) {
            try {
                System.out.println(new Machine(Program.parse(bad)).run(100));
            } catch (NumberFormatException e) {
                System.out.println("number: " + e.getMessage());
            } catch (IllegalArgumentException | NoSuchElementException e) {
                System.out.println("parse: " + e.getMessage());
            } catch (IllegalStateException e) {
                System.out.println("run: " + e.getMessage());
            }
        }
        Cell<Integer> cell = new Cell<>(1);
        cell.watch(v -> seen += v);
        cell.watch(v -> System.out.println("now " + v));
        cell.set(5);
        cell.set(5);
        cell.set(7);
        System.out.println(seen + " " + cell.get());
        Life life = new Life(".#..", "..#.", "###.", "....");
        for (int i = 0; i < 3; i++) {
            life.step();
        }
        System.out.print(life);
    }
}
