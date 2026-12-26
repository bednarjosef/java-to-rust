package app;

import com.fathzer.soft.javaluator.AbstractEvaluator;
import com.fathzer.soft.javaluator.BracketPair;
import com.fathzer.soft.javaluator.Constant;
import com.fathzer.soft.javaluator.DoubleEvaluator;
import com.fathzer.soft.javaluator.Function;
import com.fathzer.soft.javaluator.Operator;
import com.fathzer.soft.javaluator.Parameters;
import com.fathzer.soft.javaluator.StaticVariableSet;
import java.util.Arrays;
import java.util.Iterator;

/** Works out what people type: numbers, and conditions on sets of tags. */
public class Main {
    static class Conditions extends AbstractEvaluator<Boolean> {
        static final Operator NOT = new Operator("!", 1, Operator.Associativity.RIGHT, 3);
        static final Operator AND = new Operator("&", 2, Operator.Associativity.LEFT, 2);
        static final Operator OR = new Operator("|", 2, Operator.Associativity.LEFT, 1);
        static final Constant YES = new Constant("yes");
        static final Function MANY = new Function("many", 1, Integer.MAX_VALUE);

        private static Parameters parameters() {
            Parameters p = new Parameters();
            p.add(NOT);
            p.add(AND);
            p.add(OR);
            p.add(YES);
            p.add(MANY);
            p.addExpressionBracket(BracketPair.PARENTHESES);
            p.addFunctionBracket(BracketPair.PARENTHESES);
            return p;
        }

        Conditions() {
            super(parameters());
        }

        @Override
        protected Boolean toValue(String literal, Object context) {
            return ((String) context).contains(literal);
        }

        @Override
        protected Boolean evaluate(Constant constant, Object context) {
            return true;
        }

        @Override
        protected Boolean evaluate(Function function, Iterator<Boolean> arguments, Object context) {
            int n = 0;
            while (arguments.hasNext()) {
                n += arguments.next() ? 1 : 0;
            }
            return n > 1;
        }

        @Override
        protected Boolean evaluate(Operator operator, Iterator<Boolean> operands, Object context) {
            boolean first = operands.next();
            if (operator == NOT) {
                return !first;
            }
            boolean second = operands.next();
            return operator == AND ? first && second : first || second;
        }
    }

    public static void main(String[] args) {
        DoubleEvaluator numbers = new DoubleEvaluator();
        StaticVariableSet<Double> known = new StaticVariableSet<>();
        known.set("x", 3.0);
        known.set("rate", 0.25);
        for (String text : Arrays.asList("1+2*3", "(1+2)*3", "2^3^2", "-x^2", "10%4+x/rate", "sin(pi/2)+cos(0)", "max(1,x,2)-min(4,avg(1,2,3))",
                "sqrt(16)*ln(e)", "2*(3+", "5 x", "nothing+1", "round(2.6)+floor(2.6)+ceil(2.2)+abs(-1)")) {
            try {
                System.out.println(text + " = " + numbers.evaluate(text, known));
            } catch (IllegalArgumentException e) {
                System.out.println(text + " ! " + e.getMessage());
            }
        }
        Conditions tags = new Conditions();
        for (String text : new String[] {"red & !blue", "red & blue | yes", "many(red, blue, green)", "many(red)", "!(red | blue)"}) {
            System.out.println(text + " -> " + tags.evaluate(text, "red green") + " " + tags.evaluate(text, "blue"));
        }
    }
}
