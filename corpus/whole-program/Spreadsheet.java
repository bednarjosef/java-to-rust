import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;

/** A small spreadsheet: cells with numbers, texts and formulas, recalculated in order of dependency. */
/** A spreadsheet: formulas over cells that a map holds by their names, recalculated in order. */
public class Spreadsheet {
    interface Expression {
        double evaluate(Spreadsheet sheet);

        void collectReferences(Set<String> into);
    }

    record Constant(double value) implements Expression {
        public double evaluate(Spreadsheet sheet) {
            return value;
        }

        public void collectReferences(Set<String> into) {}
    }

    record Reference(String cell) implements Expression {
        public double evaluate(Spreadsheet sheet) {
            return sheet.numberAt(cell);
        }

        public void collectReferences(Set<String> into) {
            into.add(cell);
        }
    }

    record BinaryOperation(char operator, Expression left, Expression right) implements Expression {
        public double evaluate(Spreadsheet sheet) {
            double a = left.evaluate(sheet);
            double b = right.evaluate(sheet);
            switch (operator) {
                case '+':
                    return a + b;
                case '-':
                    return a - b;
                case '*':
                    return a * b;
                case '/':
                    if (b == 0) {
                        throw new FormulaException("division by zero");
                    }
                    return a / b;
                default:
                    throw new FormulaException("unknown operator " + operator);
            }
        }

        public void collectReferences(Set<String> into) {
            left.collectReferences(into);
            right.collectReferences(into);
        }
    }

    record RangeFunction(String name, String from, String to) implements Expression {
        public double evaluate(Spreadsheet sheet) {
            double sum = 0;
            int count = 0;
            double max = Double.NEGATIVE_INFINITY;
            for (String cell : cells()) {
                double value = sheet.numberAt(cell);
                sum += value;
                count++;
                max = Math.max(max, value);
            }
            return switch (name) {
                case "SUM" -> sum;
                case "AVG" -> sum / count;
                case "MAX" -> max;
                default -> throw new FormulaException("unknown function " + name);
            };
        }

        public void collectReferences(Set<String> into) {
            into.addAll(cells());
        }

        private List<String> cells() {
            List<String> result = new ArrayList<>();
            for (char column = from.charAt(0); column <= to.charAt(0); column++) {
                int first = Integer.parseInt(from.substring(1));
                int last = Integer.parseInt(to.substring(1));
                for (int row = first; row <= last; row++) {
                    result.add("" + column + row);
                }
            }
            return result;
        }
    }

    static class FormulaException extends RuntimeException {
        FormulaException(String message) {
            super(message);
        }
    }

    static class Parser {
        private final String text;
        private int position;

        Parser(String text) {
            this.text = text;
        }

        Expression parse() {
            Expression result = sum();
            if (position != text.length()) {
                throw new FormulaException("unexpected '" + text.charAt(position) + "' at " + position);
            }
            return result;
        }

        private Expression sum() {
            Expression left = product();
            while (position < text.length() && (peek() == '+' || peek() == '-')) {
                char operator = text.charAt(position++);
                left = new BinaryOperation(operator, left, product());
            }
            return left;
        }

        private Expression product() {
            Expression left = atom();
            while (position < text.length() && (peek() == '*' || peek() == '/')) {
                char operator = text.charAt(position++);
                left = new BinaryOperation(operator, left, atom());
            }
            return left;
        }

        private Expression atom() {
            if (position >= text.length()) {
                throw new FormulaException("formula ends early");
            }
            char c = peek();
            if (c == '(') {
                position++;
                Expression inner = sum();
                expect(')');
                return inner;
            }
            if (Character.isDigit(c)) {
                int start = position;
                while (position < text.length() && (Character.isDigit(peek()) || peek() == '.')) {
                    position++;
                }
                return new Constant(Double.parseDouble(text.substring(start, position)));
            }
            if (Character.isLetter(c)) {
                String word = word();
                if (position < text.length() && peek() == '(') {
                    position++;
                    String from = word();
                    expect(':');
                    String to = word();
                    expect(')');
                    return new RangeFunction(word, from, to);
                }
                return new Reference(word);
            }
            throw new FormulaException("unexpected '" + c + "' at " + position);
        }

        private String word() {
            int start = position;
            while (position < text.length() && Character.isLetterOrDigit(peek())) {
                position++;
            }
            return text.substring(start, position);
        }

        private void expect(char wanted) {
            if (position >= text.length() || peek() != wanted) {
                throw new FormulaException("expected '" + wanted + "'");
            }
            position++;
        }

        private char peek() {
            return text.charAt(position);
        }
    }

    static class Cell {
        String source;
        Expression formula;
        double value;
        String error;
        final Set<String> references = new HashSet<>();

        boolean isText() {
            return formula == null;
        }
    }

    private final Map<String, Cell> cells = new TreeMap<>();
    private final Map<String, Set<String>> dependents = new HashMap<>();
    private int evaluations;

    void set(String name, String source) {
        Cell cell = cells.computeIfAbsent(name, key -> new Cell());
        for (String reference : cell.references) {
            dependents.get(reference).remove(name);
        }
        cell.references.clear();
        cell.source = source;
        cell.formula = null;
        cell.error = null;
        cell.value = 0;
        try {
            if (source.startsWith("=")) {
                cell.formula = new Parser(source.substring(1)).parse();
                cell.formula.collectReferences(cell.references);
            } else if (!source.isEmpty() && (Character.isDigit(source.charAt(0)) || source.charAt(0) == '-')) {
                cell.formula = new Constant(Double.parseDouble(source));
            }
        } catch (FormulaException e) {
            cell.error = e.getMessage();
        }
        for (String reference : cell.references) {
            dependents.computeIfAbsent(reference, key -> new HashSet<>()).add(name);
        }
        recalculate(name);
    }

    private void recalculate(String start) {
        Map<String, Integer> waiting = new HashMap<>();
        Deque<String> pending = new ArrayDeque<>();
        pending.add(start);
        Set<String> affected = new HashSet<>();
        while (!pending.isEmpty()) {
            String name = pending.poll();
            if (!affected.add(name)) {
                continue;
            }
            for (String next : dependents.getOrDefault(name, Set.of())) {
                waiting.merge(next, 1, Integer::sum);
                pending.add(next);
            }
        }
        if (waiting.containsKey(start)) {
            for (String name : affected) {
                cells.get(name).error = "circular reference";
            }
            return;
        }
        Deque<String> ready = new ArrayDeque<>();
        ready.add(start);
        while (!ready.isEmpty()) {
            String name = ready.poll();
            Cell cell = cells.get(name);
            evaluations++;
            if (cell.formula != null) {
                try {
                    cell.value = cell.formula.evaluate(this);
                    cell.error = null;
                } catch (FormulaException e) {
                    cell.error = e.getMessage();
                }
            }
            for (String next : dependents.getOrDefault(name, Set.of())) {
                int left = waiting.get(next) - 1;
                waiting.put(next, left);
                if (left == 0) {
                    ready.add(next);
                }
            }
        }
    }

    double numberAt(String name) {
        Cell cell = cells.get(name);
        if (cell == null || cell.isText()) {
            return 0;
        }
        if (cell.error != null) {
            throw new FormulaException("error in " + name);
        }
        return cell.value;
    }

    void print() {
        for (Map.Entry<String, Cell> entry : cells.entrySet()) {
            Cell cell = entry.getValue();
            String shown;
            if (cell.error != null) {
                shown = "#" + cell.error;
            } else if (cell.isText()) {
                shown = cell.source;
            } else {
                shown = String.format("%.2f", cell.value);
            }
            System.out.printf("%-4s %-14s %s%n", entry.getKey(), cell.source, shown);
        }
        System.out.println("evaluations: " + evaluations);
    }

    public static void main(String[] args) {
        Spreadsheet sheet = new Spreadsheet();
        sheet.set("A1", "Item");
        sheet.set("B1", "12.5");
        sheet.set("B2", "7");
        sheet.set("B3", "-3.25");
        sheet.set("C1", "=B1*2");
        sheet.set("C2", "=(B1+B2)/2-1");
        sheet.set("C3", "=SUM(B1:B3)");
        sheet.set("D1", "=AVG(C1:C3)+MAX(B1:C2)");
        sheet.set("D2", "=C1/(B2-7)");
        sheet.set("D3", "=D2+1");
        sheet.print();
        sheet.set("B2", "9");
        sheet.set("E1", "=E2+1");
        sheet.set("E2", "=E1*2");
        sheet.set("F1", "=2+*3");
        sheet.set("F2", "=MIN(B1:B2)");
        sheet.set("F3", "=(1+2");
        sheet.print();
        sheet.set("E2", "5");
        sheet.set("B1", "0");
        sheet.print();
    }
}
