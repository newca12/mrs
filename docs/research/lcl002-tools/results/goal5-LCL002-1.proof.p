% SZS output start Proof for LCL002-1
% Proof : /home/fr22192/EDLA/git/mrs/docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p
cnf(c1, axiom, is_a_theorem(or(not(or(not(or(not(X0), X1)), or(X2, or(X3, X4)))), or(not(or(not(X3), X0)), or(X2, or(X4, X0))))), file('/home/fr22192/EDLA/git/mrs/docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p', 'an_CAMeredith')).
cnf(c0, axiom, ~is_a_theorem(or(not(X0), X1)) | ~is_a_theorem(X0) | is_a_theorem(X1), file('/home/fr22192/EDLA/git/mrs/docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p', 'condensed_detachment')).
cnf(c2, negated_conjecture, ~is_a_theorem(or(not(or(not(b), c)), or(not(or(a, b)), or(a, c)))), file('/home/fr22192/EDLA/git/mrs/docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p', 'an_1')).
cnf(c3, plain, ~is_a_theorem(or(not(or(not(X0), X1)), or(X2, or(X3, X4)))) | is_a_theorem(or(not(or(not(X3), X0)), or(X2, or(X4, X0)))), inference(resolution, [status(thm)], [c1, c0])).
cnf(c4, plain, is_a_theorem(or(not(or(not(X7), or(not(X5), X6))), or(not(or(not(X8), X5)), or(or(X9, X5), or(not(X5), X6))))), inference(resolution, [status(thm)], [c3, c1])).
cnf(c6, plain, is_a_theorem(or(not(or(not(or(X9, X5)), X10)), or(not(or(not(X8), X5)), or(or(not(X5), X6), X10)))), inference(resolution, [status(thm)], [c4, c3])).
cnf(c8, plain, is_a_theorem(or(not(or(not(or(not(X5), X6)), or(X9, X5))), or(not(or(not(X8), X5)), or(X15, or(X9, X5))))), inference(resolution, [status(thm)], [c6, c3])).
cnf(c15, plain, ~is_a_theorem(or(not(or(not(X5), X6)), or(X9, X5))) | is_a_theorem(or(not(or(not(X8), X5)), or(X15, or(X9, X5)))), inference(resolution, [status(thm)], [c8, c0])).
cnf(c19, plain, is_a_theorem(or(not(or(not(X8), or(not(X16), or(X20, X16)))), or(X15, or(not(or(not(X19), X16)), or(not(X16), or(X20, X16)))))), inference(resolution, [status(thm)], [c15, c1])).
cnf(c61, plain, ~is_a_theorem(or(not(X8), or(not(X16), or(X20, X16)))) | is_a_theorem(or(X15, or(not(or(not(X19), X16)), or(not(X16), or(X20, X16))))), inference(resolution, [status(thm)], [c19, c0])).
cnf(c62, plain, is_a_theorem(or(not(or(not(not(or(not(X19), X16))), X21)), or(X23, or(or(not(X16), or(X20, X16)), X21)))), inference(resolution, [status(thm)], [c19, c3])).
cnf(c328, plain, is_a_theorem(or(X15, or(not(or(not(X19), X42)), or(not(X42), or(or(not(X37), or(X41, X37)), X42))))), inference(resolution, [status(thm)], [c61, c62])).
cnf(c329, plain, ~is_a_theorem(X43) | is_a_theorem(or(not(or(not(X19), X42)), or(not(X42), or(or(not(X37), or(X41, X37)), X42)))), inference(resolution, [status(thm)], [c328, c0])).
cnf(c347, plain, is_a_theorem(or(not(or(not(X19), X42)), or(not(X42), or(or(not(X37), or(X41, X37)), X42)))), inference(resolution, [status(thm)], [c329, c1])).
cnf(c386, plain, is_a_theorem(or(not(or(not(or(not(X37), or(X41, X37))), X43)), or(not(X47), or(X47, X43)))), inference(resolution, [status(thm)], [c347, c3])).
cnf(c431, plain, is_a_theorem(or(X63, or(not(or(not(X67), X68)), or(not(X68), or(X68, X68))))), inference(resolution, [status(thm)], [c386, c61])).
cnf(c441, plain, ~is_a_theorem(X69) | is_a_theorem(or(not(or(not(X67), X68)), or(not(X68), or(X68, X68)))), inference(resolution, [status(thm)], [c431, c0])).
cnf(c461, plain, is_a_theorem(or(not(or(not(X67), X68)), or(not(X68), or(X68, X68)))), inference(resolution, [status(thm)], [c441, c1])).
cnf(c504, plain, is_a_theorem(or(not(or(not(X73), X69)), or(not(X73), or(X73, X69)))), inference(resolution, [status(thm)], [c461, c3])).
cnf(c507, plain, is_a_theorem(or(not(or(not(X77), or(X75, X75))), or(X84, or(not(X75), or(X75, X75))))), inference(resolution, [status(thm)], [c461, c15])).
cnf(c548, plain, is_a_theorem(or(not(or(not(X77), X77)), or(not(X77), or(X78, X77)))), inference(resolution, [status(thm)], [c504, c3])).
cnf(c3493, plain, is_a_theorem(or(not(or(not(not(X75)), X85)), or(X87, or(or(X75, X75), X85)))), inference(resolution, [status(thm)], [c507, c3])).
cnf(c620, plain, is_a_theorem(or(X94, or(not(or(not(X98), X95)), or(not(X95), or(X99, X95))))), inference(resolution, [status(thm)], [c548, c61])).
cnf(c3522, plain, is_a_theorem(or(not(or(not(or(X75, X75)), not(X75))), or(X90, or(X92, not(X75))))), inference(resolution, [status(thm)], [c3493, c3])).
cnf(c706, plain, ~is_a_theorem(X100) | is_a_theorem(or(not(or(not(X98), X95)), or(not(X95), or(X99, X95)))), inference(resolution, [status(thm)], [c620, c0])).
cnf(c731, plain, is_a_theorem(or(not(or(not(X98), X95)), or(not(X95), or(X99, X95)))), inference(resolution, [status(thm)], [c706, c1])).
cnf(c786, plain, is_a_theorem(or(not(or(not(X108), or(X99, X106))), or(X115, or(not(X106), or(X99, X106))))), inference(resolution, [status(thm)], [c731, c15])).
cnf(c783, plain, is_a_theorem(or(not(or(not(X103), X100)), or(not(X104), or(X104, X100)))), inference(resolution, [status(thm)], [c731, c3])).
cnf(c782, plain, ~is_a_theorem(or(not(X98), X95)) | is_a_theorem(or(not(X95), or(X99, X95))), inference(resolution, [status(thm)], [c731, c0])).
cnf(c4598, plain, ~is_a_theorem(or(not(X108), or(X99, X106))) | is_a_theorem(or(X115, or(not(X106), or(X99, X106)))), inference(resolution, [status(thm)], [c786, c0])).
cnf(c4599, plain, is_a_theorem(or(not(or(not(not(X106)), X116)), or(X118, or(or(X99, X106), X116)))), inference(resolution, [status(thm)], [c786, c3])).
cnf(c831, plain, is_a_theorem(or(not(or(not(X108), X105)), or(not(X108), or(X109, X105)))), inference(resolution, [status(thm)], [c783, c3])).
cnf(c834, plain, is_a_theorem(or(not(or(not(X113), or(X104, X111))), or(X120, or(not(X104), or(X104, X111))))), inference(resolution, [status(thm)], [c783, c15])).
cnf(c5042, plain, is_a_theorem(or(X115, or(not(or(X208, not(X191))), or(X206, or(X208, not(X191)))))), inference(resolution, [status(thm)], [c4598, c3522])).
cnf(c4628, plain, ~is_a_theorem(or(not(not(X106)), X116)) | is_a_theorem(or(X118, or(or(X99, X106), X116))), inference(resolution, [status(thm)], [c4599, c0])).
cnf(c5014, plain, is_a_theorem(or(X115, or(not(or(X225, X221)), or(not(X224), or(X225, X221))))), inference(resolution, [status(thm)], [c4598, c831])).
cnf(c963, plain, ~is_a_theorem(or(not(X108), X105)) | is_a_theorem(or(not(X108), or(X109, X105))), inference(resolution, [status(thm)], [c831, c0])).
cnf(c8844, plain, is_a_theorem(or(not(or(not(not(X104)), X121)), or(X123, or(or(X104, X111), X121)))), inference(resolution, [status(thm)], [c834, c3])).
cnf(c8843, plain, ~is_a_theorem(or(not(X113), or(X104, X111))) | is_a_theorem(or(X120, or(not(X104), or(X104, X111)))), inference(resolution, [status(thm)], [c834, c0])).
cnf(c6280, plain, ~is_a_theorem(X209) | is_a_theorem(or(not(or(X208, not(X191))), or(X206, or(X208, not(X191))))), inference(resolution, [status(thm)], [c5042, c0])).
cnf(c4731, plain, ~is_a_theorem(or(not(not(X106)), X116)) | ~is_a_theorem(X119) | is_a_theorem(or(or(X99, X106), X116)), inference(resolution, [status(thm)], [c4628, c0])).
cnf(c5149, plain, ~is_a_theorem(X226) | is_a_theorem(or(not(or(X225, X221)), or(not(X224), or(X225, X221)))), inference(resolution, [status(thm)], [c5014, c0])).
cnf(c980, plain, ~is_a_theorem(or(not(X110), X105)) | ~is_a_theorem(X110) | is_a_theorem(or(X109, X105)), inference(resolution, [status(thm)], [c963, c0])).
cnf(c8875, plain, ~is_a_theorem(or(not(not(X104)), X121)) | is_a_theorem(or(X123, or(or(X104, X111), X121))), inference(resolution, [status(thm)], [c8844, c0])).
cnf(c6402, plain, is_a_theorem(or(not(or(X208, not(X191))), or(X206, or(X208, not(X191))))), inference(resolution, [status(thm)], [c6280, c1])).
cnf(c4766, plain, ~is_a_theorem(or(not(not(X106)), X116)) | is_a_theorem(or(or(X99, X106), X116)), inference(condensation, [status(thm)], [c4731])).
cnf(c5862, plain, is_a_theorem(or(not(or(X225, X221)), or(not(X224), or(X225, X221)))), inference(resolution, [status(thm)], [c5149, c1])).
cnf(c1037, plain, ~is_a_theorem(X219) | is_a_theorem(or(X109, or(X220, X216))) | ~is_a_theorem(or(not(X219), X216)), inference(resolution, [status(thm)], [c980, c963])).
cnf(c1032, plain, ~is_a_theorem(or(not(X219), X216)) | is_a_theorem(or(X109, or(not(X219), or(X220, X216)))), inference(resolution, [status(thm)], [c980, c831])).
cnf(c8906, plain, ~is_a_theorem(or(not(not(X104)), X121)) | ~is_a_theorem(X124) | is_a_theorem(or(or(X104, X111), X121)), inference(resolution, [status(thm)], [c8875, c0])).
cnf(c6512, plain, is_a_theorem(or(not(or(not(not(X209)), X209)), or(X211, or(not(X191), X209)))), inference(resolution, [status(thm)], [c6402, c3])).
cnf(c5983, plain, ~is_a_theorem(or(X225, X221)) | is_a_theorem(or(not(X224), or(X225, X221))), inference(resolution, [status(thm)], [c5862, c0])).
cnf(c1624, plain, ~is_a_theorem(or(not(X219), X225)) | is_a_theorem(or(not(or(not(X224), X221)), or(not(X219), or(X225, X221)))), inference(resolution, [status(thm)], [c1032, c3])).
cnf(c8946, plain, ~is_a_theorem(or(not(not(X104)), X121)) | is_a_theorem(or(or(X104, X111), X121)), inference(condensation, [status(thm)], [c8906])).
cnf(c6570, plain, is_a_theorem(or(X327, or(not(or(not(X191), X209)), or(X311, or(not(X191), X209))))), inference(resolution, [status(thm)], [c6512, c4598])).
cnf(c6016, plain, ~is_a_theorem(or(X228, or(X229, X230))) | is_a_theorem(or(not(or(not(X229), X226)), or(X228, or(X230, X226)))), inference(resolution, [status(thm)], [c5983, c3])).
cnf(c6042, plain, ~is_a_theorem(or(X225, X221)) | ~is_a_theorem(X445) | is_a_theorem(or(X335, or(X446, or(X225, X221)))), inference(resolution, [status(thm)], [c5983, c1037])).
cnf(c13145, plain, ~is_a_theorem(or(not(X219), X225)) | ~is_a_theorem(or(not(X224), X221)) | is_a_theorem(or(not(X219), or(X225, X221))), inference(resolution, [status(thm)], [c1624, c0])).
cnf(c6926, plain, ~is_a_theorem(X328) | is_a_theorem(or(not(or(not(X191), X209)), or(X311, or(not(X191), X209)))), inference(resolution, [status(thm)], [c6570, c0])).
cnf(c14617, plain, ~is_a_theorem(or(not(or(a, b)), or(b, a))), inference(resolution, [status(thm)], [c6016, c2])).
cnf(c6056, plain, ~is_a_theorem(or(X225, X221)) | is_a_theorem(or(X335, or(X446, or(X225, X221)))), inference(condensation, [status(thm)], [c6042])).
cnf(c7064, plain, is_a_theorem(or(not(or(not(X191), X209)), or(X311, or(not(X191), X209)))), inference(resolution, [status(thm)], [c6926, c1])).
cnf(c6119, plain, ~is_a_theorem(or(X450, X451)) | is_a_theorem(or(not(or(not(X450), X447)), or(X449, or(X451, X447)))), inference(resolution, [status(thm)], [c6056, c3])).
cnf(c7181, plain, is_a_theorem(or(not(or(not(not(X312)), X312)), or(X314, or(X316, X312)))), inference(resolution, [status(thm)], [c7064, c3])).
cnf(c7858, plain, ~is_a_theorem(or(X450, X451)) | ~is_a_theorem(or(not(X450), X447)) | is_a_theorem(or(X449, or(X451, X447))), inference(resolution, [status(thm)], [c6119, c0])).
cnf(c7860, plain, ~is_a_theorem(or(X452, X455)) | is_a_theorem(or(not(or(not(X455), X452)), or(X454, or(X456, X452)))), inference(resolution, [status(thm)], [c6119, c3])).
cnf(c7211, plain, is_a_theorem(or(not(or(not(X320), not(X321))), or(X319, or(X321, not(X321))))), inference(resolution, [status(thm)], [c7181, c3])).
cnf(c7238, plain, is_a_theorem(or(X432, or(not(or(X316, X312)), or(X416, or(X316, X312))))), inference(resolution, [status(thm)], [c7181, c4598])).
cnf(c8303, plain, ~is_a_theorem(or(X452, X455)) | ~is_a_theorem(or(not(X455), X452)) | is_a_theorem(or(X454, or(X456, X452))), inference(resolution, [status(thm)], [c7860, c0])).
cnf(c7594, plain, is_a_theorem(or(not(or(not(X330), or(X321, not(X321)))), or(X337, or(X331, or(X321, not(X321)))))), inference(resolution, [status(thm)], [c7211, c15])).
cnf(c7443, plain, ~is_a_theorem(X433) | is_a_theorem(or(not(or(X316, X312)), or(X416, or(X316, X312)))), inference(resolution, [status(thm)], [c7238, c0])).
cnf(c15868, plain, is_a_theorem(or(not(or(not(X341), X338)), or(X340, or(or(X321, not(X321)), X338)))), inference(resolution, [status(thm)], [c7594, c3])).
cnf(c7483, plain, is_a_theorem(or(not(or(X316, X312)), or(X416, or(X316, X312)))), inference(resolution, [status(thm)], [c7443, c1])).
cnf(c15915, plain, is_a_theorem(or(not(or(not(or(X321, not(X321))), X342)), or(X344, or(X346, X342)))), inference(resolution, [status(thm)], [c15868, c3])).
cnf(c7955, plain, ~is_a_theorem(or(or(X768, X764), X451)) | is_a_theorem(or(X449, or(X451, or(X868, or(X768, X764))))), inference(resolution, [status(thm)], [c7858, c7483])).
cnf(c16219, plain, ~is_a_theorem(or(not(or(X321, not(X321))), X342)) | is_a_theorem(or(X344, or(X346, X342))), inference(resolution, [status(thm)], [c15915, c0])).
cnf(c8540, plain, ~is_a_theorem(or(or(X768, X764), X451)) | ~is_a_theorem(X869) | is_a_theorem(or(X451, or(X868, or(X768, X764)))), inference(resolution, [status(thm)], [c7955, c0])).
cnf(c16296, plain, is_a_theorem(or(X344, or(X346, or(X763, or(X663, not(X663)))))), inference(resolution, [status(thm)], [c16219, c7483])).
cnf(c8580, plain, ~is_a_theorem(or(or(X768, X764), X451)) | is_a_theorem(or(X451, or(X868, or(X768, X764)))), inference(condensation, [status(thm)], [c8540])).
cnf(c16344, plain, ~is_a_theorem(X764) | is_a_theorem(or(X346, or(X763, or(X663, not(X663))))), inference(resolution, [status(thm)], [c16296, c0])).
cnf(c8602, plain, ~is_a_theorem(or(or(X768, X764), not(X869))) | ~is_a_theorem(X869) | is_a_theorem(or(X868, or(X768, X764))), inference(resolution, [status(thm)], [c8580, c0])).
cnf(c16403, plain, is_a_theorem(or(X346, or(X763, or(X663, not(X663))))), inference(resolution, [status(thm)], [c16344, c1])).
cnf(c16514, plain, ~is_a_theorem(X764) | is_a_theorem(or(X763, or(X663, not(X663)))), inference(resolution, [status(thm)], [c16403, c0])).
cnf(c16582, plain, is_a_theorem(or(X763, or(X663, not(X663)))), inference(resolution, [status(thm)], [c16514, c1])).
cnf(c16693, plain, ~is_a_theorem(X764) | is_a_theorem(or(X663, not(X663))), inference(resolution, [status(thm)], [c16582, c0])).
cnf(c16769, plain, is_a_theorem(or(X663, not(X663))), inference(resolution, [status(thm)], [c16693, c1])).
cnf(c16905, plain, is_a_theorem(or(or(X768, X775), not(not(not(X768))))), inference(resolution, [status(thm)], [c16769, c8946])).
cnf(c16881, plain, ~is_a_theorem(X664) | is_a_theorem(not(not(X664))), inference(resolution, [status(thm)], [c16769, c0])).
cnf(c16897, plain, is_a_theorem(or(or(X763, X770), not(not(not(X770))))), inference(resolution, [status(thm)], [c16769, c4766])).
cnf(c16898, plain, ~is_a_theorem(or(X1114, X1115)) | is_a_theorem(or(X1113, or(X1115, not(not(X1114))))), inference(resolution, [status(thm)], [c16769, c7858])).
cnf(c16887, plain, ~is_a_theorem(X774) | is_a_theorem(or(X773, not(not(X774)))), inference(resolution, [status(thm)], [c16769, c980])).
cnf(c16931, plain, is_a_theorem(or(X1008, or(X1010, not(not(or(X985, not(X985))))))), inference(resolution, [status(thm)], [c16769, c16219])).
cnf(c17162, plain, ~is_a_theorem(not(not(X1544))) | is_a_theorem(or(X1644, or(X1544, X1540))), inference(resolution, [status(thm)], [c16905, c8602])).
cnf(c19571, plain, ~is_a_theorem(or(X1114, X1115)) | ~is_a_theorem(X1116) | is_a_theorem(or(X1115, not(not(X1114)))), inference(resolution, [status(thm)], [c16898, c0])).
cnf(c18631, plain, ~is_a_theorem(X1011) | is_a_theorem(or(X1010, not(not(or(X985, not(X985)))))), inference(resolution, [status(thm)], [c16931, c0])).
cnf(c17636, plain, ~is_a_theorem(not(not(X1544))) | ~is_a_theorem(X1645) | is_a_theorem(or(X1544, X1540)), inference(resolution, [status(thm)], [c17162, c0])).
cnf(c19615, plain, ~is_a_theorem(or(X1114, X1115)) | is_a_theorem(or(X1115, not(not(X1114)))), inference(condensation, [status(thm)], [c19571])).
cnf(c19013, plain, is_a_theorem(or(X1010, not(not(or(X985, not(X985)))))), inference(resolution, [status(thm)], [c18631, c1])).
cnf(c17697, plain, ~is_a_theorem(not(not(X1544))) | is_a_theorem(or(X1544, X1540)), inference(condensation, [status(thm)], [c17636])).
cnf(c19637, plain, ~is_a_theorem(or(X1114, not(X1116))) | ~is_a_theorem(X1116) | is_a_theorem(not(not(X1114))), inference(resolution, [status(thm)], [c19615, c0])).
cnf(c19640, plain, ~is_a_theorem(or(X1114, not(X1226))) | ~is_a_theorem(X1226) | is_a_theorem(or(X1225, not(not(X1114)))), inference(resolution, [status(thm)], [c19615, c980])).
cnf(c19128, plain, ~is_a_theorem(X1011) | is_a_theorem(not(not(or(X985, not(X985))))), inference(resolution, [status(thm)], [c19013, c0])).
cnf(c17721, plain, is_a_theorem(or(X2209, X1540)) | ~is_a_theorem(X2209), inference(resolution, [status(thm)], [c17697, c16881])).
cnf(c19701, plain, ~is_a_theorem(not(X2231)) | is_a_theorem(not(not(X2232))) | ~is_a_theorem(or(X2231, X2232)), inference(resolution, [status(thm)], [c19637, c19615])).
cnf(c19185, plain, is_a_theorem(not(not(or(X985, not(X985))))), inference(resolution, [status(thm)], [c19128, c1])).
cnf(c17732, plain, ~is_a_theorem(not(X2308)) | is_a_theorem(or(not(X2305), or(X2309, X2305))), inference(resolution, [status(thm)], [c17721, c782])).
cnf(c19810, plain, ~is_a_theorem(not(X3006)) | is_a_theorem(not(not(not(not(X3007))))) | ~is_a_theorem(X3007), inference(resolution, [status(thm)], [c19701, c16887])).
cnf(c17910, plain, is_a_theorem(or(not(X2305), or(X2309, X2305))) | ~is_a_theorem(X2974), inference(resolution, [status(thm)], [c17732, c16881])).
cnf(c19864, plain, is_a_theorem(not(not(not(not(X3007))))) | ~is_a_theorem(X3007), inference(resolution, [status(thm)], [c19810, c19185])).
cnf(c17911, plain, is_a_theorem(or(not(X2305), or(X2309, X2305))), inference(resolution, [status(thm)], [c17910, c1])).
cnf(c19878, plain, ~is_a_theorem(X3007) | is_a_theorem(or(not(not(X3007)), X4548)), inference(resolution, [status(thm)], [c19864, c17697])).
cnf(c18056, plain, is_a_theorem(or(X2430, or(not(X2414), or(X2414, X2421)))), inference(resolution, [status(thm)], [c17911, c8843])).
cnf(c18054, plain, ~is_a_theorem(or(or(X2309, X2765), X2765)) | is_a_theorem(or(X2764, or(X2766, or(X2309, X2765)))), inference(resolution, [status(thm)], [c17911, c8303])).
cnf(c19918, plain, ~is_a_theorem(X3007) | ~is_a_theorem(or(not(X4768), X4774)) | is_a_theorem(or(not(X4768), or(X4774, X4770))), inference(resolution, [status(thm)], [c19878, c13145])).
cnf(c18142, plain, ~is_a_theorem(X2431) | is_a_theorem(or(not(X2414), or(X2414, X2421))), inference(resolution, [status(thm)], [c18056, c0])).
cnf(c19931, plain, ~is_a_theorem(or(not(X4768), X4774)) | is_a_theorem(or(not(X4768), or(X4774, X4770))), inference(condensation, [status(thm)], [c19918])).
cnf(c18201, plain, is_a_theorem(or(not(X2414), or(X2414, X2421))), inference(resolution, [status(thm)], [c18142, c1])).
cnf(c21698, plain, ~is_a_theorem(or(not(X4775), X4774)) | ~is_a_theorem(X4775) | is_a_theorem(or(X4774, X4770)), inference(resolution, [status(thm)], [c19931, c0])).
cnf(c18341, plain, ~is_a_theorem(or(or(X2877, X2421), X2877)) | is_a_theorem(or(X2876, or(X2878, or(X2877, X2421)))), inference(resolution, [status(thm)], [c18201, c8303])).
cnf(c75238, plain, is_a_theorem(or(X2876, or(X2878, or(not(not(not(X3649))), X3649)))), inference(resolution, [status(thm)], [c18341, c16897])).
cnf(c75458, plain, ~is_a_theorem(X3650) | is_a_theorem(or(X2878, or(not(not(not(X3649))), X3649))), inference(resolution, [status(thm)], [c75238, c0])).
cnf(c75620, plain, is_a_theorem(or(X2878, or(not(not(not(X3649))), X3649))), inference(resolution, [status(thm)], [c75458, c1])).
cnf(c76060, plain, ~is_a_theorem(X3650) | is_a_theorem(or(not(not(not(X3649))), X3649)), inference(resolution, [status(thm)], [c75620, c0])).
cnf(c76120, plain, is_a_theorem(or(not(not(not(X3649))), X3649)), inference(resolution, [status(thm)], [c76060, c1])).
cnf(c76573, plain, is_a_theorem(or(or(not(X3771), X3761), X3771)), inference(resolution, [status(thm)], [c76120, c8946])).
cnf(c76740, plain, is_a_theorem(or(X6536, or(X6538, or(not(X6537), X6537)))), inference(resolution, [status(thm)], [c76573, c18054])).
cnf(c76766, plain, ~is_a_theorem(X6539) | is_a_theorem(or(X6538, or(not(X6537), X6537))), inference(resolution, [status(thm)], [c76740, c0])).
cnf(c76820, plain, is_a_theorem(or(X6538, or(not(X6537), X6537))), inference(resolution, [status(thm)], [c76766, c1])).
cnf(c77308, plain, ~is_a_theorem(X11314) | is_a_theorem(or(or(not(X6537), X6537), X11309)), inference(resolution, [status(thm)], [c76820, c21698])).
cnf(c77265, plain, ~is_a_theorem(X6539) | is_a_theorem(or(not(X6537), X6537)), inference(resolution, [status(thm)], [c76820, c0])).
cnf(c77886, plain, is_a_theorem(or(or(not(X6537), X6537), X11309)), inference(resolution, [status(thm)], [c77308, c1])).
cnf(c77325, plain, is_a_theorem(or(not(X6537), X6537)), inference(resolution, [status(thm)], [c77265, c1])).
cnf(c78343, plain, ~is_a_theorem(X12536) | is_a_theorem(or(X12535, not(not(or(not(X6537), X6537))))), inference(resolution, [status(thm)], [c77886, c19640])).
cnf(c77781, plain, ~is_a_theorem(or(X6985, X6989)) | is_a_theorem(or(X6987, or(X6989, X6985))), inference(resolution, [status(thm)], [c77325, c7858])).
cnf(c82914, plain, is_a_theorem(or(X12535, not(not(or(not(X6537), X6537))))), inference(resolution, [status(thm)], [c78343, c1])).
cnf(c78830, plain, ~is_a_theorem(or(X6985, X6989)) | ~is_a_theorem(X6990) | is_a_theorem(or(X6989, X6985)), inference(resolution, [status(thm)], [c77781, c0])).
cnf(c78886, plain, ~is_a_theorem(or(X6985, X6989)) | is_a_theorem(or(X6989, X6985)), inference(condensation, [status(thm)], [c78830])).
cnf(c83461, plain, is_a_theorem(or(not(not(or(not(X6537), X6537))), X19521)), inference(resolution, [status(thm)], [c82914, c78886])).
cnf(c79015, plain, is_a_theorem(or(not(not(X8104)), X8105)) | ~is_a_theorem(or(X8104, X8105)), inference(resolution, [status(thm)], [c78886, c19615])).
cnf(c83497, plain, ~is_a_theorem(X20638) | is_a_theorem(not(not(not(not(or(not(X6537), X6537)))))), inference(resolution, [status(thm)], [c83461, c19637])).
cnf(c80175, plain, ~is_a_theorem(or(X8104, X8107)) | ~is_a_theorem(not(X8104)) | is_a_theorem(X8107), inference(resolution, [status(thm)], [c79015, c0])).
cnf(c89217, plain, is_a_theorem(not(not(not(not(or(not(X6537), X6537)))))), inference(resolution, [status(thm)], [c83497, c1])).
cnf(c80595, plain, ~is_a_theorem(not(not(not(X16212)))) | is_a_theorem(X16213) | ~is_a_theorem(or(X16212, X16213)), inference(resolution, [status(thm)], [c80175, c79015])).
cnf(c89753, plain, is_a_theorem(X22751) | ~is_a_theorem(or(not(or(not(X6537), X6537)), X22751)), inference(resolution, [status(thm)], [c89217, c80595])).
cnf(c89770, plain, is_a_theorem(or(X22980, or(X22982, X22978))) | ~is_a_theorem(or(X22980, or(X22978, X22982))), inference(resolution, [status(thm)], [c89753, c6016])).
cnf(c102089, plain, is_a_theorem(or(not(or(X22978, X22982)), or(X22982, X22978))), inference(resolution, [status(thm)], [c89770, c77325])).
cnf(c102350, plain, $false, inference(subsumption_resolution, [status(thm)], [c14617, c102089])).
% SZS output end Proof for LCL002-1
