package app;

import net.objecthunter.exp4j.Expression;
import net.objecthunter.exp4j.ExpressionBuilder;
import net.objecthunter.exp4j.ValidationResult;
import net.objecthunter.exp4j.function.Function;
import net.objecthunter.exp4j.operator.Operator;

/** A calculator with variables, functions and operators of its own. */
public class Main {
    private static void show(String text) {
        try {
            double value = new ExpressionBuilder(text).variables("x", "y").build().setVariable("x", 3).setVariable("y", -0.5).evaluate();
            System.out.println(text + " = " + String.format("%.6f", value));
        } catch (IllegalArgumentException | ArithmeticException e) {
            System.out.println(text + ": " + e.getClass().getSimpleName() + ": " + e.getMessage());
        }
    }

    public static void main(String[] args) {
        for (String text : new String[] {"1 + 2 * 3", "2^3^2", "-2^2", "(x + y) * 4 / 3", "3 sin(y) cos(x) / (x - 2)", "sqrt(16) + abs(-3) % 2",
            "log10(1000) + log2(8) + log(e)", "pi * x^2", "2x + 3y", "7 / 0", "cbrt(27) - ceil(1.2) + floor(-1.2)", "signum(-4) * exp(1)",
            "1.5e3 + 2E-2", "-(-3)", "sin()", "2 * z", "(1 + 2", "1 +", "pow(2, 10)", ""}) {
            show(text);
        }
        Function average = new Function("avg", 3) {
            @Override
            public double apply(double... args) {
                return (args[0] + args[1] + args[2]) / args.length;
            }
        };
        Function logarithm = new Function("logb", 2) {
            @Override
            public double apply(double... args) {
                return Math.log(args[0]) / Math.log(args[1]);
            }
        };
        Operator factorial = new Operator("!", 1, true, Operator.PRECEDENCE_POWER + 1) {
            @Override
            public double apply(double... args) {
                int n = (int) args[0];
                if (n != args[0] || n < 0) {
                    throw new IllegalArgumentException("Operand for factorial has to be a whole number that is not negative");
                }
                double result = 1;
                for (int i = 2; i <= n; i++) {
                    result *= i;
                }
                return result;
            }
        };
        Operator atLeast = new Operator(">=", 2, true, Operator.PRECEDENCE_ADDITION - 1) {
            @Override
            public double apply(double... values) {
                return values[0] >= values[1] ? 1d : 0d;
            }
        };
        Expression mine = new ExpressionBuilder("avg(a, 2, 3!) + logb(8, 2) + (a >= 2)")
            .functions(average, logarithm).operator(factorial).operator(atLeast).variable("a").build();
        for (int a = 0; a < 5; a += 2) {
            System.out.println(a + " -> " + mine.setVariable("a", a).evaluate());
        }
        ValidationResult missing = new ExpressionBuilder("a + b * 2").variables("a", "b").build().validate();
        System.out.println(missing.isValid() + " " + missing.getErrors());
        System.out.println(new ExpressionBuilder("a + b * 2").variables("a", "b").build().setVariable("a", 1).setVariable("b", 1).validate().isValid());
        try {
            new ExpressionBuilder("3!").operator(factorial).build();
            System.out.println(new ExpressionBuilder("2.5!").operator(factorial).build().evaluate());
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
