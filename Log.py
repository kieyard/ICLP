#imports necassary scripts
import tkinter as tk
import ICLP
import DragAndDropFrames as DnDF 

#cretes frame for log
def CreateLogFrame(root):
	LogFrame = DnDF.DnDFrame(root, bg = "grey", highlightbackground = "black", highlightthickness=5)
	LogFrame.place(relx = 0.1, rely = 0.9, relwidth = 0.9, relheight = 0.1)	

	global Log 
	Log = tk.Label(LogFrame, justify = tk.LEFT, anchor = "w")
	Log.place(relx = 0, rely = 0, relwidth = 1, relheight =1)
	#Log["text"] = "hello world"
	global LogOutput 
	LogOutput = ["Log Created \n"]

#prints passed in entry to log
def OutputToLog(LogEntry):
	if (len(LogOutput) >= 5):
		del LogOutput[0]
		LogOutput.append(LogEntry + "\n")
	else:
		LogOutput.append(LogEntry + "\n")

	LogText = ""
	for i in range(len(LogOutput)):
		LogText = LogText + LogOutput[i]

	Log["text"] = LogText
