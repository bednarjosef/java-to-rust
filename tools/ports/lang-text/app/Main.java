package app;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import org.apache.commons.lang3.Range;
import org.apache.commons.lang3.BitField;
import org.apache.commons.lang3.Conversion;
import org.apache.commons.lang3.builder.CompareToBuilder;
import org.apache.commons.lang3.builder.EqualsBuilder;
import org.apache.commons.lang3.builder.HashCodeBuilder;
import org.apache.commons.lang3.math.Fraction;
import org.apache.commons.lang3.math.IEEE754rUtils;
import org.apache.commons.lang3.math.NumberUtils;
import org.apache.commons.lang3.mutable.MutableInt;
import org.apache.commons.lang3.mutable.MutableObject;
import org.apache.commons.lang3.text.StrBuilder;
import org.apache.commons.lang3.text.StrTokenizer;
import org.apache.commons.lang3.text.WordUtils;
import org.apache.commons.lang3.tuple.ImmutablePair;
import org.apache.commons.lang3.tuple.MutablePair;
import org.apache.commons.lang3.tuple.Pair;
import org.apache.commons.lang3.tuple.Triple;

/** A recipe book: fractions, ranges, pairs, words. */
public class Main {
    static final class Ingredient implements Comparable<Ingredient> {
        final String name;
        final Fraction cups;
        final int rank;

        Ingredient(String name, Fraction cups, int rank) {
            this.name = name;
            this.cups = cups;
            this.rank = rank;
        }

        @Override
        public int compareTo(Ingredient other) {
            return new CompareToBuilder().append(rank, other.rank).append(name, other.name).toComparison();
        }

        @Override
        public boolean equals(Object o) {
            if (!(o instanceof Ingredient)) {
                return false;
            }
            Ingredient other = (Ingredient) o;
            return new EqualsBuilder().append(name, other.name).append(rank, other.rank).isEquals();
        }

        @Override
        public int hashCode() {
            return new HashCodeBuilder(17, 37).append(name).append(rank).toHashCode();
        }
    }

    public static void main(String[] args) {
        List<Ingredient> all = new ArrayList<>();
        all.add(new Ingredient("sugar", Fraction.getFraction("3/4"), 2));
        all.add(new Ingredient("flour", Fraction.getFraction(2, 1, 3), 1));
        all.add(new Ingredient("butter", Fraction.getFraction(0.625), 2));
        all.add(new Ingredient("milk", Fraction.getReducedFraction(6, 8), 3));
        Collections.sort(all);
        Fraction sum = Fraction.ZERO;
        for (Ingredient i : all) {
            sum = sum.add(i.cups);
            System.out.println(i.name + " " + i.cups + " = " + i.cups.toProperString() + " x1.5: " + i.cups.multiplyBy(Fraction.getFraction(3, 2)).toProperString());
        }
        System.out.println("sum " + sum.toProperString() + " " + sum.doubleValue() + " " + sum.getProperWhole() + " " + sum.getProperNumerator());
        System.out.println(sum.subtract(Fraction.ONE).divideBy(Fraction.TWO_THIRDS) + " " + Fraction.ONE_HALF.pow(3) + " " + Fraction.THREE_QUARTERS.invert().negate() + " " + sum.compareTo(Fraction.ONE));
        try {
            Fraction.getFraction(1, 0);
        } catch (ArithmeticException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(all.get(0).equals(all.get(1)) + " " + all.get(0).equals(new Ingredient("flour", sum, 1)) + " " + all.get(0).hashCode());

        System.out.println(NumberUtils.toInt("42", -1) + " " + NumberUtils.toInt("4x2", -1) + " " + NumberUtils.toDouble("2.5e3") + " " + NumberUtils.isCreatable("0x1F") + " "
            + NumberUtils.isCreatable("1.2.3") + " " + NumberUtils.isDigits("123") + " " + NumberUtils.isParsable("-12.5") + " " + NumberUtils.max(3, 9, 4) + " " + NumberUtils.min(3.5, 2.5) + " " + IEEE754rUtils.max(1.0, Double.NaN));
        System.out.println(NumberUtils.createInteger("0x10") + " " + NumberUtils.createLong("-77") + " " + NumberUtils.compare(3, 5));

        Range<Integer> range = Range.of(1, 10);
        Range<Integer> other = Range.of(7, 15);
        System.out.println(range + " " + range.contains(5) + " " + range.isBefore(12) + " " + range.isOverlappedBy(other) + " " + range.intersectionWith(other) + " " + range.fit(99) + " " + range.elementCompareTo(0));
        Range<String> words = Range.of("apple", "mango");
        System.out.println(words.contains("banana") + " " + words.contains("zebra") + " " + words.getMaximum());

        Pair<String, Integer> pair = Pair.of("one", 1);
        MutablePair<String, Integer> changing = MutablePair.of("two", 2);
        changing.setRight(22);
        System.out.println(pair + " " + changing.getLeft() + changing.getRight() + " " + pair.equals(ImmutablePair.of("one", 1)) + " " + pair.compareTo(Pair.of("one", 2)) + " " + Triple.of("a", 2, 'c'));
        MutableInt counter = new MutableInt(5);
        counter.increment();
        counter.add(10);
        MutableObject<String> last = new MutableObject<>("none");
        last.setValue("some" + counter.getAndIncrement());
        System.out.println(counter.intValue() + " " + last.getValue() + " " + counter);

        System.out.println(WordUtils.wrap("The quick brown fox jumps over the lazy dog and runs away from the angry bear", 20));
        System.out.println(WordUtils.capitalizeFully("hELLO wORLD of-words", ' ', '-') + " " + WordUtils.initials("Ben John Lee") + " " + WordUtils.swapCase("The Dog"));
        StrBuilder text = new StrBuilder();
        text.append("alpha").appendSeparator(", ").append("beta").appendSeparator(", ").appendFixedWidthPadLeft(7, 3, '0').appendln("");
        text.replaceAll("a", "A").insert(0, "> ").deleteFirst("beta").reverse();
        System.out.println(text.trim() + " " + text.length() + " " + text.indexOf("hp") + " " + text.startsWith("7"));
        StrTokenizer tokens = StrTokenizer.getCSVInstance(" a, \"b, c\" ,, d ");
        while (tokens.hasNext()) {
            System.out.print("[" + tokens.next() + "]");
        }
        System.out.println(" " + tokens.getTokenList().size());

        BitField red = new BitField(0xF800);
        BitField green = new BitField(0x07E0);
        int pixel = red.setValue(green.setValue(0, 33), 17);
        System.out.println(pixel + " " + red.getValue(pixel) + " " + green.getValue(pixel) + " " + green.isSet(pixel) + " " + red.clear(pixel));
        System.out.println(Conversion.intToHexDigit(11) + " " + Conversion.hexDigitToInt('c') + " " + Conversion.intToHex(0xCAFE, 0, "", 0, 4));
    }
}
