import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Runs scripts of a small language: a lexer, a parser that builds a tree, and an evaluator with
 * functions and nested environments.
 */
public class ScriptRunner {
    static final int DEFAULT_ROUNDS = 400;

    static final String SCRIPT = """
            function fib(n) {
              if (n < 2) { return n; }
              return fib(n - 1) + fib(n - 2);
            }
            function gcd(a, b) {
              while (b != 0) { let rest = a % b; a = b; b = rest; }
              return a;
            }
            function collatz(n) {
              let steps = 0;
              while (n != 1) {
                if (n % 2 == 0) { n = n / 2; } else { n = 3 * n + 1; }
                steps = steps + 1;
              }
              return steps;
            }
            let total = 0;
            let i = 1;
            while (i <= 120) {
              total = total + gcd(i * 12, 90 + round) + collatz(i);
              i = i + 1;
            }
            print("steps and divisors", total);
            print("fib", fib(16));
            """;

    enum TokenType { NUMBER, TEXT, NAME, SYMBOL, END }

    record Token(TokenType type, String text, int line) {
        boolean is(String symbol) {
            return type != TokenType.TEXT && text.equals(symbol);
        }
    }

    static class ScriptException extends RuntimeException {
        ScriptException(String message, int line) {
            super(message + " in line " + line);
        }
    }

    static class Lexer {
        private final String source;
        private int position = 0;
        private int line = 1;

        Lexer(String source) {
            this.source = source;
        }

        List<Token> tokens() {
            List<Token> tokens = new ArrayList<>();
            while (true) {
                skipSpace();
                if (position >= source.length()) {
                    tokens.add(new Token(TokenType.END, "", line));
                    return tokens;
                }
                tokens.add(next());
            }
        }

        private void skipSpace() {
            while (position < source.length() && Character.isWhitespace(source.charAt(position))) {
                if (source.charAt(position) == '\n') {
                    line++;
                }
                position++;
            }
        }

        private Token next() {
            char c = source.charAt(position);
            int start = position;
            if (Character.isDigit(c)) {
                while (position < source.length() && Character.isDigit(source.charAt(position))) {
                    position++;
                }
                return new Token(TokenType.NUMBER, source.substring(start, position), line);
            }
            if (Character.isLetter(c)) {
                while (position < source.length() && Character.isLetterOrDigit(source.charAt(position))) {
                    position++;
                }
                return new Token(TokenType.NAME, source.substring(start, position), line);
            }
            if (c == '"') {
                int end = source.indexOf('"', position + 1);
                if (end < 0) {
                    throw new ScriptException("Text without an end", line);
                }
                position = end + 1;
                return new Token(TokenType.TEXT, source.substring(start + 1, end), line);
            }
            position++;
            if ((c == '=' || c == '!' || c == '<' || c == '>') && position < source.length()
                    && source.charAt(position) == '=') {
                position++;
            }
            return new Token(TokenType.SYMBOL, source.substring(start, position), line);
        }
    }

    static class Environment {
        private final Map<String, Long> values = new HashMap<>();
        private final Environment parent;

        Environment(Environment parent) {
            this.parent = parent;
        }

        void define(String name, long value) {
            values.put(name, value);
        }

        long get(String name) {
            Long value = values.get(name);
            if (value != null) {
                return value;
            }
            if (parent == null) {
                throw new IllegalStateException("Unknown variable " + name);
            }
            return parent.get(name);
        }

        void assign(String name, long value) {
            if (values.containsKey(name)) {
                values.put(name, value);
            } else if (parent != null) {
                parent.assign(name, value);
            } else {
                throw new IllegalStateException("Unknown variable " + name);
            }
        }
    }

    interface Expression {
        long evaluate(Interpreter interpreter, Environment environment);
    }

    record NumberExpression(long value) implements Expression {
        @Override
        public long evaluate(Interpreter interpreter, Environment environment) {
            return value;
        }
    }

    record VariableExpression(String name) implements Expression {
        @Override
        public long evaluate(Interpreter interpreter, Environment environment) {
            return environment.get(name);
        }
    }

    record BinaryExpression(Expression left, String operator, Expression right) implements Expression {
        @Override
        public long evaluate(Interpreter interpreter, Environment environment) {
            long a = left.evaluate(interpreter, environment);
            long b = right.evaluate(interpreter, environment);
            return switch (operator) {
                case "+" -> a + b;
                case "-" -> a - b;
                case "*" -> a * b;
                case "/" -> a / b;
                case "%" -> a % b;
                case "<" -> a < b ? 1 : 0;
                case "<=" -> a <= b ? 1 : 0;
                case ">" -> a > b ? 1 : 0;
                case ">=" -> a >= b ? 1 : 0;
                case "==" -> a == b ? 1 : 0;
                case "!=" -> a != b ? 1 : 0;
                default -> throw new IllegalStateException("Unknown operator " + operator);
            };
        }
    }

    record CallExpression(String name, List<Expression> arguments) implements Expression {
        @Override
        public long evaluate(Interpreter interpreter, Environment environment) {
            List<Long> values = new ArrayList<>();
            for (Expression argument : arguments) {
                values.add(argument.evaluate(interpreter, environment));
            }
            return interpreter.call(name, values);
        }
    }

    interface Statement {
        /** Runs the statement, and gives the value of a return statement or null. */
        Long execute(Interpreter interpreter, Environment environment);
    }

    record LetStatement(String name, Expression value) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            environment.define(name, value.evaluate(interpreter, environment));
            return null;
        }
    }

    record AssignStatement(String name, Expression value) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            environment.assign(name, value.evaluate(interpreter, environment));
            return null;
        }
    }

    record ReturnStatement(Expression value) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            return value.evaluate(interpreter, environment);
        }
    }

    record PrintStatement(String label, Expression value) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            interpreter.print(label + ": " + value.evaluate(interpreter, environment));
            return null;
        }
    }

    record Block(List<Statement> statements) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            for (Statement statement : statements) {
                Long result = statement.execute(interpreter, environment);
                if (result != null) {
                    return result;
                }
            }
            return null;
        }
    }

    record IfStatement(Expression condition, Block then, Block otherwise) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            if (condition.evaluate(interpreter, environment) != 0) {
                return then.execute(interpreter, new Environment(environment));
            }
            if (otherwise != null) {
                return otherwise.execute(interpreter, new Environment(environment));
            }
            return null;
        }
    }

    record WhileStatement(Expression condition, Block body) implements Statement {
        @Override
        public Long execute(Interpreter interpreter, Environment environment) {
            while (condition.evaluate(interpreter, environment) != 0) {
                Long result = body.execute(interpreter, new Environment(environment));
                if (result != null) {
                    return result;
                }
            }
            return null;
        }
    }

    record Function(String name, List<String> parameters, Block body) {
    }

    static class Parser {
        private final List<Token> tokens;
        private int position = 0;
        private final Map<String, Function> functions = new HashMap<>();

        Parser(List<Token> tokens) {
            this.tokens = tokens;
        }

        Block parse() {
            List<Statement> statements = new ArrayList<>();
            while (peek().type() != TokenType.END) {
                if (peek().is("function")) {
                    Function function = function();
                    functions.put(function.name(), function);
                } else {
                    statements.add(statement());
                }
            }
            return new Block(statements);
        }

        Map<String, Function> functions() {
            return functions;
        }

        private Token peek() {
            return tokens.get(position);
        }

        private Token take() {
            return tokens.get(position++);
        }

        private void expect(String symbol) {
            Token token = take();
            if (!token.is(symbol)) {
                throw new ScriptException("Expected " + symbol + " and found " + token.text(), token.line());
            }
        }

        private boolean accept(String symbol) {
            if (peek().is(symbol)) {
                position++;
                return true;
            }
            return false;
        }

        private Function function() {
            expect("function");
            String name = take().text();
            List<String> parameters = new ArrayList<>();
            expect("(");
            while (!accept(")")) {
                parameters.add(take().text());
                accept(",");
            }
            return new Function(name, parameters, block());
        }

        private Block block() {
            expect("{");
            List<Statement> statements = new ArrayList<>();
            while (!accept("}")) {
                statements.add(statement());
            }
            return new Block(statements);
        }

        private Statement statement() {
            if (accept("if")) {
                expect("(");
                Expression condition = comparison();
                expect(")");
                Block then = block();
                return new IfStatement(condition, then, accept("else") ? block() : null);
            }
            if (accept("while")) {
                expect("(");
                Expression condition = comparison();
                expect(")");
                return new WhileStatement(condition, block());
            }
            Statement statement;
            if (accept("let")) {
                String name = take().text();
                expect("=");
                statement = new LetStatement(name, comparison());
            } else if (accept("return")) {
                statement = new ReturnStatement(comparison());
            } else if (accept("print")) {
                expect("(");
                String label = take().text();
                expect(",");
                statement = new PrintStatement(label, comparison());
                expect(")");
            } else {
                String name = take().text();
                expect("=");
                statement = new AssignStatement(name, comparison());
            }
            expect(";");
            return statement;
        }

        private Expression comparison() {
            Expression left = sum();
            while (peek().is("<") || peek().is("<=") || peek().is(">") || peek().is(">=")
                    || peek().is("==") || peek().is("!=")) {
                String operator = take().text();
                left = new BinaryExpression(left, operator, sum());
            }
            return left;
        }

        private Expression sum() {
            Expression left = product();
            while (peek().is("+") || peek().is("-")) {
                String operator = take().text();
                left = new BinaryExpression(left, operator, product());
            }
            return left;
        }

        private Expression product() {
            Expression left = primary();
            while (peek().is("*") || peek().is("/") || peek().is("%")) {
                String operator = take().text();
                left = new BinaryExpression(left, operator, primary());
            }
            return left;
        }

        private Expression primary() {
            Token token = take();
            if (token.type() == TokenType.NUMBER) {
                return new NumberExpression(Long.parseLong(token.text()));
            }
            if (token.is("(")) {
                Expression inner = comparison();
                expect(")");
                return inner;
            }
            if (token.type() != TokenType.NAME) {
                throw new ScriptException("Unexpected " + token.text(), token.line());
            }
            if (!accept("(")) {
                return new VariableExpression(token.text());
            }
            List<Expression> arguments = new ArrayList<>();
            while (!accept(")")) {
                arguments.add(comparison());
                accept(",");
            }
            return new CallExpression(token.text(), arguments);
        }
    }

    static class Interpreter {
        private final Map<String, Function> functions;
        private final Environment globals = new Environment(null);
        private final StringBuilder output = new StringBuilder();
        private long calls = 0;

        Interpreter(Map<String, Function> functions) {
            this.functions = functions;
        }

        void set(String name, long value) {
            globals.define(name, value);
        }

        void run(Block program) {
            program.execute(this, globals);
        }

        long call(String name, List<Long> arguments) {
            Function function = functions.get(name);
            if (function == null) {
                throw new IllegalStateException("Unknown function " + name);
            }
            calls++;
            Environment local = new Environment(globals);
            for (int i = 0; i < arguments.size(); i++) {
                local.define(function.parameters().get(i), arguments.get(i));
            }
            Long result = function.body().execute(this, local);
            return result == null ? 0 : result;
        }

        void print(String text) {
            output.append(text).append('\n');
        }

        String output() {
            return output.toString();
        }

        long calls() {
            return calls;
        }
    }

    public static void main(String[] args) {
        int rounds = args.length > 0 ? Integer.parseInt(args[0]) : DEFAULT_ROUNDS;
        long calls = 0;
        long checksum = 0;
        for (int round = 0; round < rounds; round++) {
            Parser parser = new Parser(new Lexer(SCRIPT).tokens());
            Block program = parser.parse();
            Interpreter interpreter = new Interpreter(parser.functions());
            interpreter.set("round", round);
            interpreter.run(program);
            calls += interpreter.calls();
            for (char c : interpreter.output().toCharArray()) {
                checksum = checksum * 31 + c;
            }
            if (round % 100 == 0) {
                System.out.print("Round " + round + "\n" + interpreter.output());
            }
        }
        System.out.println("Calls: " + calls);
        System.out.println("Checksum: " + checksum);
        try {
            new Parser(new Lexer("let a = 1;\nlet b 2;").tokens()).parse();
        } catch (ScriptException e) {
            System.out.println("Error: " + e.getMessage());
        }
    }
}
