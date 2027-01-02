# Transcript: EuroProofNet WG2 — Geoff Sutcliffe on Proof Verification & GDV

> **Source:** EuroProofNet Working Group 2 (WG2: Automated Theorem Proving)  
> **Speaker:** Geoff Sutcliffe (University of Miami)  
> **Video URL:** <https://www.youtube.com/watch?v=mLCbQHh_bSI>  
> **Recorded:** EuroProofNet WG2 Meeting  
> **Document Status:** Primary research transcript for MRS proof verification and ProoVer study.

---

## Abstract & Context

In this talk, Geoff Sutcliffe discusses:
1. **The Philosophy of Trust in ATP Systems**: Differentiating between *status correctness* (answering `Theorem` vs. `Non-Theorem` correctly) and *artifact correctness* (producing a sound, valid, and comprehensible proof DAG or model).
2. **The GDV Verifier Architecture**: Why GDV avoids *inference rule replay* (which suffers from rapid rule churn across provers like CVC5 or Vampire) in favor of **semantic consequence verification** governed by the TPTP/TSTP semantic status ontology (the "ice cream ontology").
3. **GDV-LP**: Integration with Zenon Modulo and Dedukti/Lambdapi at ENS Paris-Saclay for formal proof checking.
4. **Analysis of Proofs from CASC**:
   - Massive parent redundancy (e.g., Drodi producing 1,219 parents for an AVATAR SAT step where only 63 were required; Leo-III producing 950 parents where 14 were required).
   - Coarse-grained external solver calls (e.g., `inference(e, ...)` in Leo-III) without sub-proof grafting or UNSAT core extraction.
   - Structural defects across modern provers preventing immediate adoption of full verification tracks in CASC.
5. **The ProoVer Competition**: The genesis and format of ProoVer (organized with Julie Cailler and Simon Guilloud) to evaluate proof verifiers on valid vs. subtly corrupted proofs.

---

## Full Timestamped Transcript

### Part 1: Philosophy of Trust & The Purpose of Verification

**[00:01]**  
*Session Chair (Mathias):* Yes. And so Geoff will talk about his GDV, his verification attempt with SInE on Vampire in a slightly different way. We had the talk by Anna where she talked about changing Vampire to do proofs, and what Geoff is trying to do is something different, namely not changing the solver. Geoff, the floor is yours.

*Geoff Sutcliffe:* Thank you. Yeah. So the core of this talk came out of the work I was doing at ENS Paris-Saclay integrating Lambdapi into the bottom end of my verifier GDV. But since then I've done more and I've been philosophizing a bit on: why do I do this? Why am I spending my summers in France? Well, there's good reasons, but why do we want to trust, and when do we want to trust? So I'm going to sort of hammer some stuff on the front about that, and then at the end I want to talk briefly about some of the experiences we had at the competition this year and some of the proofs that came out and some of their features that are interesting and worth discussing.

**[01:06]**  
So it's a matter of trust, and what I'm trying to look at is what are we trying to trust. When we run a theorem prover or any software, two things come to my mind. Firstly: is it giving the right answer? You know, does it say theorem or non-theorem correctly? That being the status of the problem. And then secondly: do we want the artifact to be correct? The proof, the model structure, whatever it is. There's two things going on there. 

And then I thought to myself, well, why exactly should I do this? I found two reasons in my head. One is you're trying to show that a tool or a toolchain works reliably and will reliably give you the correct status or the correct artifact. An example of that is work I did at NASA. We had a toolchain to do some verification of software and a certification system, and the FAA in fact wanted to know that this toolchain was reliable. So they didn't actually care about the individual proofs; they just wanted to know that the toolchain was correct.

**[02:11]**  
And then in other situations—what people always call the mission-critical proofs—we really want to know: is the proof a correct one? I always give this example: the well-known Aunt Agatha problem. If you give it to ChatGPT or Gemini, it quite often blames the butler, where in fact it was a suicide. And if you're in Texas, the butler's only got two weeks before he's sitting in a chair with electric cables connected! So you want the actual proof artifact to be correct in those situations. 

In general, there you've got untrustworthy tools, sub-symbolic systems, and you want to then verify them using a symbolic system to check that these sub-symbolic statistical systems are correct. So that sort of gave me the when, what, and where. 

And then I thought, well, what's the whole process? What do I go through when I'm looking at provers in the TPTP context? Firstly, when should we be doing this building of trust—doing the checking of the status and the proof artifact or model artifact? Well, clearly developers do it during development to test what they're doing and make sure they're doing it right. And then there's users who, for their particular artifacts, get a proof and this proof matters—it tells you who's guilty or some medical conclusion.

**[03:35]**  
They want to build trust in that. In medical situations, you might have a pacemaker that runs on software. The question is: should you deploy it in somebody's chest before you've built trust in that software, or should you wait, but then the patient dies because you waited? So there's a notion of when it's worth waiting. 

I was at Dagstuhl in January or February and we were talking about how do you do this verification. Many people there had this idea: well, there's a theoretical story and we have a trustworthy core inside Isabelle. Haniel Barbosa said, "Well, I trust the Isabelle core." And my answer was, "Well, why do you trust it?" And he said, "Well, it's 4,000 lines of ML." And I said, "Do you trust 4,000 lines of ML written by a graduate student in Munich?" I mean, is that a way to trust software? I don't do that. And also, I think there's theoretical limits there. 

From the real practical point of view—which is the sort of world I live in—I think of things going like this little flowchart for any system, maybe a theorem prover. You give it some problem and you've got a choice: is this a trusted system? If it's not, well then you've got an untrusted solution. 

The next step I do in theorem proving: I run a new theorem prover across the TPTP. I see: do any of its results contradict what I know? Does it meet expectations? I'm just looking at the status there, not a proof artifact. And if it contradicts three other theorem provers, I write to them and say, "Hey, there's a bug and I think I don't trust you a little bit. I accumulate negative evidence." This seems to be the way some of the competitions work: the answer from the majority is correct—democracy.

---

### Part 2: Verification Flow, GDV, and ProoVer Genesis

**[05:36]**  
On the other hand, if the status is correct, I then want to check the artifact—the proof artifact or the model. First thing: is it syntactically well-formed? Strangely, in the competition I got lots of badly formed proofs. But if it's well-formed, you can hand it to the verifier, and that's where my GDV kicks in (or whatever verifier you love to use, like Carcara or a SAT verifier). If it doesn't pass a verifier, that's negative evidence; if it does, whoopee, you've got positive evidence! 

Then, one of the things I noticed given a verified solution is: is it usable? Can the user comprehend it? I was just talking to Mathias now: I have genuine theorem provers with genuine old-fashioned inference rules which have 600 parents in the inference. Well, is that usable? 600 parents—what do you do with that sort of inference? Can you understand it or make use of it in a practical sense? I'd say if it's not really comprehensible, in the trash; otherwise, it's useful. Of course, this upper circle goes round: you accumulate evidence to the point that you trust it.

**[06:47]**  
For example, I've always said I trust Otter, the old Otter prover by Bill McCune, because it's battle-hardened. So many people have used it in different contexts that I trust it based on its usage. When you have trusted solutions, you can kind of short-circuit all of that. 

That's the process that I run in my world, and I think we genuinely all do that. You write a bit of software, you don't trust it because you've been hacking it, and you say, "Does it give the right answer in all my test cases?" If it gives a wrong answer, you immediately go back to your source code. But if it gives the right answer, you might later verify the artifact that comes out with some verifier that you trust. 

Taking that directly into the theorem proving context: people know what automated theorem proving is, and I hope everybody knows what the TPTP world is. If you don't, please take out your laptops now and make that your homepage!

**[08:00]**  
Of course, it's my large collection of problems, solutions, and a language—this beautiful language. I have the great, big, beautiful language, thanks Donald Trump! And the ontologies for what the results can be out of a theorem prover (positive and negative ones), a whole lot of online services for preparing problems, running tools, and analyzing solutions. It's my verifier that sits in this last block over here. 

I've just put in for the TPTP Tea Party number 15 at FLOC next year. We all know the CADE competition (CASC) where provers compete. Next year, we're going to have a parallel competition called **ProoVer**, being run by Julie Cailler and Simon Guilloud, where we're going to have verifiers competing. If you own a proof verifier that can read my format for proofs, please enter our ProoVer competition! We're going to see if we can fool your verifier, or how well your verifier can perform up against proofs and things that are known to be bad proofs.

**[09:25]**  
In software, of course, bugs are a reality. Theorem provers look like this to me: a spaghetti of code with bugs in them. There are various ways theorem proving software can be wrong: it can be incomplete (we accept incompleteness because we have finite resources), or unsound (giving the wrong answer). Occasionally I've found they give the correct status, but the proof artifact is wrong! They give the right answer for the wrong reason, and that's kind of a sad thing too. 

When you run an ATP system, what comes out are proofs. Does it meet expectations against what other provers have said or what I know from external reasons? Then I run a logical verifier—in my case, GDV. 

If I say to you "Vampire, do you trust Vampire?", do you trust Vampire to always give you the correct answer? Sort of, mostly, but not always when it's a new release, because I find mistakes when I do my testing and report it to Martin and Andrei and they say, "Oh damn it, yeah, we made a mistake, let's fix that."

**[11:14]**  
If you ask, "Do you trust the E prover from Stephan Schulz?", you might have a different degree of trust because it's engineered in a very solid way. If you ask about other provers, you might say no. This level of trust comes through an accumulation of evidence of your own, or looking at my database. 

So how do I represent proofs? This picture of trust is from the South Korean army—another guy shoots an apple off your head. I wanted to get a picture of William Tell, but if you make a mistake here, it's really going to hurt!

---

### Part 3: TPTP / TSTP Syntax, Semantic Roles & Statuses

**[12:14]**  
People might be aware of the TPTP language. It's Prolog-like with human-readable syntax—not S-expressions, which are better for computers but worse for people because people don't read bracket-bracket. 

*Stephan Schulz:* I know Lispers will disagree.  
*Geoff Sutcliffe:* I know, but you'll be wrong. It's okay to disagree when you're wrong, Stephan! 

Anyway, so people might be familiar with this language and here's a first-order example. An important part of this is that every formula is given a role to say to the tool you're giving it to: this is what this formula is in the context of what I'm sending you (e.g., `axiom`, `lemma`, `conjecture`). In contrast, if you look at the same language, it is used for problems as it is for proofs and for models. 

Here's an example part of a proof that comes out of Otter or Prover9. This is a lemma. Notice here that in a proof, the inference steps are recorded.

**[13:46]**  
There's like that which is this: it says that's the name of the inference rule, and GDV doesn't care what you write there. You can put `black_magic` and that would be fine as well! What GDV relies on is this **status** over here that tells you what is this formula with respect to its parents. 

This is saying this formula is a `theorem` with respect to its parents. That's a very common status, but it's not always the case. When you do Skolemization, the Skolemized formula is not a theorem of its parents; it's a satisfiability-preserving step (`esa`). When you negate the conjecture for proof by refutation, you get a `counter_theorem` because you're negating it; it's not a theorem. And then you can put the parents. In this particular example, this unit deletion has got two parents: one is a nested inference which hasn't been written out, and the other parent is formula number 11 higher up in the file.

**[14:48]**  
This syntax works, it's all online and hyperlinked, and we have the grammar in ANTLR so you can make a parser as fast as you want. TPTP started in CNF back in the 1990s, then FOF, then THF, then typed first-order (TFF), extended first-order (TXF with boolean terms), and non-classical logics for modal and deontic logics. Most recently, we now have dependently typed higher-order logic coming into the TPTP world, releasing in the next couple of months (work largely by Daniel Ramos and Cezary Kaliszyk).

**[15:51]**  
Let's do it by example: here's a little story that "All men are created equal. John is a human and got an F grade. Someone is a human who got an A grade. An A grade is not the same as an F grade. Grades are not humans. Therefore, there is a human other than John." We write it in first-order logic with axioms and conjecture.

**[16:52]**  
This is the proof by E. First, I print out all the problem formulas, because it's really important to check that your proof is a proof of the problem that was sent in, not a proof of something else. Then we've got the steps here. We see the negation of the conjecture going on, and notice the status is `counter_theorem`, which indicates that when you're verifying that, you should be checking that this is the negation of that correctly. Then here we see the Skolemization step: notice this is a satisfiability-preserving step (`esa`).

**[17:55]**  
Let's look at step 28: inference `F = A`, coming from `rw` (rewrite). It's a theorem, and its parents are inference 17 and 25. 17 is the grade of the Skolem is A; 25 is John is the Skolem. Concluding that gives the grade of John is A, and with 14 (grade of John is F), it tells you `F = A`, leading to contradiction. 

This is the artifact that I verify. The key is the status of each inference, which tells you the semantic relationship between the parents and what is inferred down the bottom, in this success ontology (the "ice cream ontology").

---

### Part 4: Semantic Verification vs. Rule Replay

**[19:11]**  
In particular, what I do is look at the various ways an inference step could be successful: the inferred formula is a theorem of the input formula, or counter_theorem when negating, or verification statuses. These status values, fully defined on a semantic basis, tell you the relationship, and that's all you need to know in order to do verification.

**[20:12]**  
You don't need to actually implement every inference rule to do inference rule replay. The reason why I don't believe in that—and why I don't believe that any verifier that believes in inference rule replay will ever succeed—is this: **every Tuesday morning, Andy Reynolds wakes up with a new inference rule in his head, and he implements it by Tuesday lunchtime!** 

Any verifier for SMT coming out of CVC5 is always going to be playing catch-up. When Stephan invents a new inference rule, he just says it's an inference rule that produces a theorem. And I say, "Cool. I don't care what you did. I'm just going to check that you did take some input and produce a theorem of that input."

**[21:17]**  
Here's how GDV works:
1. **Structural verification:** Making sure it has the correct structure. Is it acyclic? If it's a refutation, does it end at false? When you negate the conjecture, you never do an inference between the negated conjecture and the conjecture, because then it's too easy to get a refutation! I look at things like assumptions: if I'm doing proofs that come out of the Mizar library, have you discharged all your assumptions? In the competition this year, I implemented much of this checking, and that revealed weaknesses in the proofs that came out of pretty much all of the provers. You would think getting the structure correct would be the easy part, but people made mistakes there.
2. **Semantic verification:** Step number one is making sure that the leaves of the proof across the top do actually come from the original input problem, showing a proof of the original problem, not something else made up. Then I look at the semantic status of each inference step. For `theorem` (logical consequence), I generate a proof obligation from the parents to the inferred formula ($P_1 \dots P_n \models I$) and give it to something I trust. I used to give it to Otter, but Otter is really not strong enough anymore, so I tend to use E.

**[22:22]**  
For `counter_theorem` when you negate the conjecture, or Skolemization, you need to do something different. Skolemization: everybody is all up in arms—you better use Hilbert epsilon terms, or you better do this or that. Michael Rawson and I have got another way using higher-order logic based on Dale Miller's kind of ideas, but you need to do something different when doing Skolemization and similar things. In fact, this is a topic of great debate between the Vampire people and me: they do all sorts of weird inferences.

**[24:04]**  
Clearly, those guys do rock cocaine when they invent their inferences—it's weird stuff! You can run this online: choose GDV, your favorite verifier, and push the go button.

---

### Part 5: Lambdapi, Dedukti, and the GDV-LP Pipeline

**[25:11]**  
Now, what if you don't trust Otter? What if you don't trust Stephan? What do you do? 

This was the work I did with the people at ENS Paris-Saclay. Rather than using Otter or E down here, we started using **Zenon Modulo** from Guillaume Burel. What Zenon Modulo will do is output Lambdapi terms, and then we put those all together and use the Lambdapi checker or one of the other Lambdapi term checkers in order to verify the proof. 

All the structural verification still takes place, and at the moment I've got this latest version of my Skolemization checker called **Askwith**, written with the help of Alexander Steen. People, for good reason, trust the Dedukti framework and all the work that's been done there.

**[26:24]**  
If I look at a bunch of Lambdapi terms, my brain just goes—that's it. I can't read them! Maybe Anna can, but I can't read Lambdapi terms in my head; it hurts me too much. 

What are we working on at the moment?
1. We have a proof format for clausal connection tableaux that came out of the Weidenbach 60 workshop; we can verify these tableaux in GDV.
2. I'm working with Alexander Steen and students on verifying Tarskian models and Kripke models.
3. The ProoVer competition: taking ~100 good proofs, breaking 50 in subtle or obvious ways, handing them over to verifiers, and seeing which verifiers can most correctly detect bad proofs and good proofs.
4. Reasoning about modalities: when computers talk in probabilities, people often think in modalities ("it's likely that tool gives the correct answer"). What do these modalities mean?

---

### Part 6: Pathologies in CASC Proofs: Parent Bloat & Delegation

**[29:45]**  
*Mathias:* What happened at CASC?  
*Participant:* I'd like to see the Lambdapi code that you output for your proofs!  
*Geoff Sutcliffe:* If you email me, I will do a run and store all files and send you a zip of it.

**[30:50]**  
Let's talk about CASC. Here are the proofs from CASC. 

Let me find this one here from **Drodi**, the system out of Oscar Contreras. Here's the proof by Drodi. Down at the bottom, you can see these proofs get into horribly big things because he does AVATAR. And there's the last proof step.

**[31:59]**  
This is the list of the parents. In that proof step, **there are 1,219 parents!** 

So then I went out and I extracted that proof step and ran it again, and it turned out that **only 63 of those parents were actually needed** for the proof step! Oscar tries to minimize the list, but he just used some hacky algorithm, so he doesn't extract exactly what was needed. It was done by a SAT solver.

**[33:02]**  
I found extreme examples: I got one from **Leo-III that had 950 parents and only needed 14 of them** to actually do the inference! What is happening is these guys take the entire list of everything they sent down to the SMT, SAT, or ATP (in the case of Leo, sent to E), and then report that entire list as the parents rather than trying to find the UNSAT core. This is not good. 

One of the things I plan for the competition next year is to somehow put some pressure on removing redundancy on the parent list. How you do that is hard, but it came out of this observation.

**[34:09]**  
Here is Leo-III's proof of some higher-order thing. We go to the end of the proof. Look at the parent list. What is the inference rule? The inference rule is called `e`, because it's a call to E! 

Now we have to ask ourselves: is calling an external system really a single inference step? Inside E, there are a whole lot of inference steps. E did some work; in fact, E used only 14 of these parents to get a compact proof. An optimal thing to do would be to take the proof of these subsystems and graft it—expand it, expose it, and graft it into the bottom of the proof that called the subsystem. Alexander Steen is working on that in Leo-III: extracting E's proof and grafting it into his proofs rather than just saying `inference(e, ...)`.

**[35:19]**  
Generally, there is a more general question: **what is the acceptable granularity of a proof?** Is calling E an acceptable step? If he optimized it to 14 parents and just said `inference(e)`, is that acceptable, or does it have to be exposed at finer granularity? Next year's TPTP Tea Party is going to focus on: what is an acceptable proof, and how can one be produced?

*Stephan Schulz:* Can E say in one step, "I just called E"?  
*Geoff Sutcliffe:* E can't verify all of its own inference steps, correct Stephan?  
*Stephan Schulz:* Yes.  
*Geoff Sutcliffe:* Because when you put an inference step as a problem, the strategy gets changed and E does something different and can't do its own step!

**[36:23]**  
And so these matter. If you have a proof artifact in a planning system (converting PDDL to logic), the proof is the sequence of steps, so having a properly formatted proof matters. I'm looking for input and suggestions of how I can clearly define what is an acceptable proof in what contexts.

---

### Part 7: Q&A & The Road to Full Verification

**[37:42]**  
*Audience Question (Mathias):* Will there be a full verification track at TPTP/CASC next year? One where you take the runtime of the solver plus the runtime of the checker?

*Geoff Sutcliffe:* No, there won't be, for a very pragmatic reason: the proofs coming out of automated theorem provers... I thought this year I could get them structurally correct, but my observations are that **the developers need another year to get their proofs to be structurally correct.** I'll do structural testing again next year, and test that leaves follow from the problem, but not full verification. Maybe in 2027 for that.

**[38:42]**  
*Geoff Sutcliffe:* Stephan, when you call PicoSAT, do you extract the UNSAT core in the inference?  
*Stephan Schulz:* Yes.  
*Geoff Sutcliffe:* And you get that information back from PicoSAT?  
*Stephan Schulz:* Yes.  
*Geoff Sutcliffe:* Okay, so that's what I think everybody needs to be doing, and it's clearly not the case at the moment. If you call an SMT solver, getting the UNSAT core is technically possible—it's just technical work that takes time. Now it's up to developers of Leo, Vampire, Drodi, and others to extract the UNSAT core when calling subsystems.

**[41:22]**  
*Audience Question:* Do you have tools for detecting redundancies in advance so you can accost developers?

*Geoff Sutcliffe:* What I can do, like that example I showed, is extract the inference step, set it as a verification problem, and run another theorem prover that tells me which parents it used. You have to be careful because another prover might use a different set of parents, but I can certainly detect cases automatically.

**[42:23]**  
*Geoff Sutcliffe:* All right, good. Thank you very much, everybody!
