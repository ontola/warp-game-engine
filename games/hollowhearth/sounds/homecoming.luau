-- Two tolls of the supper bell carry all the way down into the mines.
length(2.4)
local brass = sine(392)*decay(1.48,2)*.22 + sine(798)*decay(.88,2)*.11 + sine(1133)*decay(.47,3)*.06
return brass + after(.72,brass)
