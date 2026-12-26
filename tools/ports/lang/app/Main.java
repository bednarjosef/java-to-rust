package app;

import java.util.Arrays;
import java.util.List;
import org.apache.commons.lang3.StringUtils;
import org.apache.commons.lang3.CharSetUtils;
import org.apache.commons.lang3.CharUtils;
import org.apache.commons.lang3.ArrayUtils;
import org.apache.commons.lang3.BooleanUtils;

/** A report of a small shop: texts are cleaned, padded, compared and taken apart with StringUtils. */
public class Main {
    private static String slug(String title) {
        String plain = StringUtils.stripAccents(StringUtils.normalizeSpace(title)).toLowerCase();
        return StringUtils.strip(CharSetUtils.squeeze(StringUtils.replaceChars(plain, " _/!?.,", "-------"), "-"), "-");
    }

    private static void row(String name, int count, String note) {
        System.out.println(StringUtils.rightPad(StringUtils.abbreviate(name, 16), 18, '.')
            + StringUtils.leftPad(String.valueOf(count), 5) + " |" + StringUtils.center(StringUtils.defaultIfBlank(note, "-"), 14) + "|");
    }

    public static void main(String[] args) {
        for (String title : new String[] {"  Crème  brûlée, à la carte! ", "Hello___World / again", "Ünïcödé?!"}) {
            System.out.println("'" + title + "' -> " + slug(title));
        }
        row("Apples", 12, "fresh");
        row("A very long name of a product", 7, " ");
        row("Pears", 100000, null);

        String line = "key = value ; other=thing;;last = one";
        for (String part : StringUtils.split(line, ';')) {
            String key = StringUtils.trim(StringUtils.substringBefore(part, "="));
            String value = StringUtils.trimToNull(StringUtils.substringAfter(part, "="));
            System.out.println(key + " -> " + value);
        }
        System.out.println(Arrays.toString(StringUtils.splitPreserveAllTokens("a,,b,", ',')));
        System.out.println(Arrays.toString(StringUtils.splitByWholeSeparator("a--b-c--d", "--")));
        System.out.println(Arrays.toString(StringUtils.splitByCharacterTypeCamelCase("parseHTTPRequest2Go")));
        System.out.println(Arrays.toString(StringUtils.substringsBetween("[a][bc][] x", "[", "]")));
        System.out.println(StringUtils.substringBetween("<b>bold</b>", "<b>", "</b>"));
        System.out.println(StringUtils.join(new int[] {1, 2, 3}, '+') + " " + StringUtils.join(List.of("x", "y", "z"), ", "));
        System.out.println(StringUtils.capitalize("hello") + " " + StringUtils.uncapitalize("Hello") + " " + StringUtils.swapCase("Hello World"));
        System.out.println(StringUtils.reverse("stressed") + " " + StringUtils.reverseDelimited("a.b.c", '.'));
        System.out.println(StringUtils.repeat("ab", 3) + " " + StringUtils.repeat("ab", ",", 3));
        System.out.println(StringUtils.getLevenshteinDistance("kitten", "sitting") + " " + StringUtils.getLevenshteinDistance("elephant", "hippo", 7)
            + " " + StringUtils.getLevenshteinDistance("elephant", "hippo", 6));
        System.out.println(StringUtils.difference("i am a machine", "i am a robot") + " " + StringUtils.indexOfDifference("abcde", "abxyz")
            + " " + StringUtils.getCommonPrefix("interview", "internet", "interval"));
        System.out.println(StringUtils.isBlank(" \t") + " " + StringUtils.isEmpty("") + " " + StringUtils.isNumeric("12345") + " "
            + StringUtils.isAlpha("abc1") + " " + StringUtils.isAlphanumericSpace("ab 1") + " " + StringUtils.isAllUpperCase("ABC") + " " + StringUtils.isMixedCase("aB"));
        System.out.println(StringUtils.countMatches("abracadabra", "abra") + " " + StringUtils.countMatches("banana", 'a'));
        System.out.println(StringUtils.containsIgnoreCase("The Quick Fox", "quick") + " " + StringUtils.containsAny("zebra", 'x', 'b') + " "
            + StringUtils.containsOnly("aabb", "ab") + " " + StringUtils.containsNone("hello", "xyz"));
        System.out.println(StringUtils.equalsIgnoreCase("ABC", "abc") + " " + StringUtils.equalsAny("b", "a", "b") + " " + StringUtils.compare("a", "b") + " " + StringUtils.compare(null, "b"));
        System.out.println(StringUtils.ordinalIndexOf("aabaabaa", "b", 2) + " " + StringUtils.lastOrdinalIndexOf("aabaabaa", "a", 3) + " " + StringUtils.indexOfAny("zzabyycdxx", "cd", "ab"));
        System.out.println(StringUtils.replaceEach("the quick brown fox", new String[] {"quick", "fox"}, new String[] {"slow", "cat"})
            + " | " + StringUtils.replaceOnce("aba", "a", "z") + " | " + StringUtils.replaceIgnoreCase("aBcAbC", "abc", "x") + " | " + StringUtils.remove("queued", 'u'));
        System.out.println(StringUtils.overlay("abcdef", "zzzz", 2, 4) + " " + StringUtils.truncate("abcdefg", 4) + " " + StringUtils.left("abc", 2) + StringUtils.right("abc", 2) + StringUtils.mid("abcdef", 2, 2));
        System.out.println(StringUtils.rotate("abcdefg", 2) + " " + StringUtils.wrap("ab", '"') + " " + StringUtils.unwrap("'ab'", '\'') + " " + StringUtils.appendIfMissing("file", ".txt") + " " + StringUtils.prependIfMissing("site.org", "www."));
        System.out.println(StringUtils.chomp("line\r\n") + "|" + StringUtils.chop("abc") + "|" + StringUtils.deleteWhitespace(" a b\tc ") + "|" + StringUtils.removeEnd("www.domain.com", ".com") + "|" + StringUtils.stripEnd("120.00", ".0"));
        System.out.println(StringUtils.abbreviateMiddle("a long sentence with a middle", "..", 15) + " " + StringUtils.getDigits("(541) 754-3010"));
        System.out.println(StringUtils.isAnyBlank("a", null) + " " + StringUtils.isNoneBlank("a", "b") + " " + StringUtils.firstNonBlank(null, " ", "c"));

        int[] numbers = {5, 3, 8, 3};
        numbers = ArrayUtils.add(numbers, 9);
        numbers = ArrayUtils.removeElement(numbers, 3);
        ArrayUtils.reverse(numbers);
        System.out.println(Arrays.toString(numbers) + " " + ArrayUtils.contains(numbers, 8) + " " + ArrayUtils.indexOf(numbers, 5)
            + " " + ArrayUtils.isSorted(numbers) + " " + Arrays.toString(ArrayUtils.subarray(numbers, 1, 3)));
        Integer[] boxed = ArrayUtils.toObject(numbers);
        System.out.println(boxed.length + " " + Arrays.toString(ArrayUtils.toPrimitive(boxed)) + " " + Arrays.toString(ArrayUtils.addAll(new String[] {"a"}, "b", "c")));
        ArrayUtils.shift(numbers, 1);
        System.out.println(Arrays.toString(numbers) + " " + Arrays.toString(ArrayUtils.insert(2, numbers, 7, 7)));
        System.out.println(BooleanUtils.toBoolean("yes") + " " + BooleanUtils.toBooleanObject("maybe") + " " + BooleanUtils.toStringYesNo(true) + " " + BooleanUtils.xor(new boolean[] {true, false, true}) + " " + BooleanUtils.toInteger(true));
        System.out.println(CharSetUtils.count("hello", "k-o") + " " + CharSetUtils.delete("hello", "hl") + " " + CharSetUtils.keep("hello", "hl") + " " + CharUtils.unicodeEscaped('A') + " " + CharUtils.toIntValue('7') + " " + CharUtils.isAsciiAlphaUpper('g'));
    }
}
